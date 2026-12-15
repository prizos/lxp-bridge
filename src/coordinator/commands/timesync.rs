use crate::prelude::*;

use chrono::TimeZone;

use lxp::{
    packet::{DeviceFunction, TranslatedData},
    session::Session,
};

// Without knowing the timezone, only correct differences this small: anything bigger is more
// likely to be the inverter being right and us not knowing its timezone (eg a container left on
// UTC) than its clock having drifted.
pub const MAX_CHANGE_WITHOUT_TIMEZONE: i64 = 15 * 60;

pub struct TimeSync {
    channels: Channels,
    inverter: config::Inverter,
    timezone_known: bool,
}

impl TimeSync {
    // timezone_known says whether local time here is known to be what the inverter should show;
    // see Utils::timezone_known
    pub fn new(channels: Channels, inverter: config::Inverter, timezone_known: bool) -> Self {
        Self {
            channels,
            inverter,
            timezone_known,
        }
    }

    pub async fn run(&self) -> Result<()> {
        let packet = Packet::TranslatedData(TranslatedData {
            datalog: self.inverter.datalog(),
            device_function: DeviceFunction::ReadHold,
            inverter: self.inverter.serial(),
            register: 12,
            values: vec![3, 0],
        });

        let mut session = Session::new(&self.channels, &self.inverter).await;
        if let Packet::TranslatedData(td) = session.request(&packet).await? {
            if td.values.len() < 6 {
                bail!("inverter time reply too short: {:?}", td.values);
            }

            let year = td.values[0] as u32;
            let month = td.values[1] as u32;
            let day = td.values[2] as u32;
            let hour = td.values[3] as u32;
            let minute = td.values[4] as u32;
            let second = td.values[5] as u32;

            // pretend inverter is in Utc to avoid ambiguous time conversions and timezones
            let dt = chrono::Utc
                .with_ymd_and_hms(2000 + year as i32, month, day, hour, minute, second)
                .single();

            // get current time in Utc, then add the appropriate offset so we can compare to
            // inverter time correctly
            let offset_in_sec =
                chrono::Duration::seconds(chrono::Local::now().offset().local_minus_utc() as i64);
            let now = Utils::utc() + offset_in_sec;

            let limit = chrono::Duration::seconds(120);

            let needs_update = match dt {
                Some(dt) => {
                    let difference = dt - now;
                    debug!(
                        "inverter {} time difference is {}",
                        self.inverter.datalog(),
                        difference
                    );

                    let needs_update = difference > limit || -difference > limit;

                    if needs_update
                        && !self.timezone_known
                        && difference.num_seconds().abs() > MAX_CHANGE_WITHOUT_TIMEZONE
                    {
                        bail!(
                            "inverter {} clock is {}s away from local time here, which may only mean the timezone here is wrong, so it has not been changed. Set the TZ environment variable to the inverter's timezone (eg TZ=Europe/London) to allow it",
                            self.inverter.datalog(),
                            difference.num_seconds()
                        );
                    }

                    needs_update
                }
                None => {
                    if !self.timezone_known {
                        bail!(
                            "inverter {} has an invalid time {:?}, but it has not been changed as the timezone is unknown. Set the TZ environment variable to the inverter's timezone (eg TZ=Europe/London) to allow it",
                            self.inverter.datalog(),
                            td.values
                        );
                    }

                    warn!(
                        "inverter {} has an invalid time: {:?}",
                        self.inverter.datalog(),
                        td.values
                    );

                    true
                }
            };

            if needs_update {
                info!(
                    "setting inverter {} time to {}",
                    self.inverter.datalog(),
                    now.naive_utc()
                );
                let packet = self.set_time_packet(now);

                if let Packet::TranslatedData(_) = session.request(&packet).await? {
                    debug!("time set ok");
                } else {
                    warn!("time set didn't get confirmation reply!");
                }
            }
        }

        Ok(())
    }

    fn set_time_packet(&self, now: chrono::DateTime<chrono::Utc>) -> Packet {
        use chrono::{Datelike, Timelike};

        Packet::TranslatedData(TranslatedData {
            datalog: self.inverter.datalog(),
            device_function: DeviceFunction::WriteMulti,
            inverter: self.inverter.serial(),
            register: 12,
            values: vec![
                (now.year() - 2000) as u8,
                now.month() as u8,
                now.day() as u8,
                now.hour() as u8,
                now.minute() as u8,
                now.second() as u8,
            ],
        })
    }
}
