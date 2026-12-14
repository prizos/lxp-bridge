use crate::prelude::*;

use chrono::TimeZone;

use lxp::{
    packet::{DeviceFunction, TranslatedData},
    session::Session,
};

pub struct TimeSync {
    channels: Channels,
    inverter: config::Inverter,
}

impl TimeSync {
    pub fn new(channels: Channels, inverter: config::Inverter) -> Self {
        Self { channels, inverter }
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
                    debug!(
                        "inverter {} time difference is {}",
                        self.inverter.datalog(),
                        dt - now
                    );

                    dt - now > limit || now - dt > limit
                }
                None => {
                    warn!(
                        "inverter {} has an invalid time: {:?}",
                        self.inverter.datalog(),
                        td.values
                    );

                    true
                }
            };

            if needs_update {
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
