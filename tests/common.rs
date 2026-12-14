#![allow(dead_code)]

pub use lxp_bridge::prelude::*;

pub use {crate::broadcast::error::TryRecvError, mockito::*, serde_json::json};

pub struct Factory();
impl Factory {
    pub fn example_config() -> config::Config {
        Config::new("config.yaml.example".to_owned()).unwrap()
    }

    pub fn example_config_wrapped() -> config::ConfigWrapper {
        ConfigWrapper::new("config.yaml.example".to_owned()).unwrap()
    }

    pub fn inverter() -> config::Inverter {
        config::Inverter {
            enabled: true,
            port: 8000,
            host: "localhost".to_owned(),
            datalog: Serial::from_str("2222222222").unwrap(),
            serial: Serial::from_str("5555555555").unwrap(),
            heartbeats: None,
            publish_holdings_on_connect: None,
            read_timeout: None,
            reconnect_delay_seconds: None,
            request_interval_ms: None,
            hold_cache_seconds: None,
        }
    }

    pub fn read_input_1() -> lxp::packet::ReadInput1 {
        lxp::packet::ReadInput1 {
            status: 16,
            v_pv_1: 0.0,
            v_pv_2: 0.0,
            v_pv_3: 0.0,
            v_bat: 49.1,
            soc: 55,
            soh: 0,
            internal_fault: 5,
            p_pv: 0,
            p_pv_1: 0,
            p_pv_2: 0,
            p_pv_3: 0,
            p_battery: -813,
            p_charge: 0,
            p_discharge: 813,
            v_ac_r: 246.3,
            v_ac_s: 409.6,
            v_ac_t: 0.0,
            f_ac: 50.02,
            p_inv: 732,
            p_rec: 0,
            pf: 1.0,
            v_eps_r: 246.3,
            v_eps_s: 256.0,
            v_eps_t: 2875.2,
            f_eps: 50.02,
            p_eps: 0,
            s_eps: 0,
            p_grid: -10,
            p_to_grid: 10,
            p_to_user: 0,
            e_pv_day: 0.0,
            e_pv_day_1: 0.0,
            e_pv_day_2: 0.0,
            e_pv_day_3: 0.0,
            e_inv_day: 5.9,
            e_rec_day: 2.2,
            e_chg_day: 2.2,
            e_dischg_day: 7.5,
            e_eps_day: 0.0,
            e_to_grid_day: 0.2,
            e_to_user_day: 3.2,
            v_bus_1: 373.2,
            v_bus_2: 293.5,
            time: UnixTime::now(),
            datalog: Serial::from_str("1234567890").unwrap(),
        }
    }

    pub fn read_input_2() -> lxp::packet::ReadInput2 {
        lxp::packet::ReadInput2 {
            e_pv_all: 4215.8,
            e_pv_all_1: 4215.8,
            e_pv_all_2: 0.0,
            e_pv_all_3: 0.0,
            e_inv_all: 3249.1,
            e_rec_all: 3919.5,
            e_chg_all: 4392.6,
            e_dischg_all: 4092.7,
            e_eps_all: 0.0,
            e_to_grid_all: 979.6,
            e_to_user_all: 5889.8,
            fault_code: 5,
            warning_code: 3,
            t_inner: 49,
            t_rad_1: 36,
            t_rad_2: 37,
            t_bat: 0,
            runtime: 67589346,
            time: UnixTime::now(),
            datalog: Serial::from_str("1234567890").unwrap(),
        }
    }

    pub fn read_input_3() -> lxp::packet::ReadInput3 {
        lxp::packet::ReadInput3 {
            max_chg_curr: 150.0,
            max_dischg_curr: 150.0,
            charge_volt_ref: 53.2,
            dischg_cut_volt: 40.0,
            bat_status_0: 0,
            bat_status_1: 0,
            bat_status_2: 0,
            bat_status_3: 0,
            bat_status_4: 0,
            bat_status_5: 192,
            bat_status_6: 0,
            bat_status_7: 0,
            bat_status_8: 0,
            bat_status_9: 0,
            bat_status_inv: 3,
            bat_count: 6,
            bat_capacity: 0,
            bat_current: 0.0,
            bms_event_1: 1,
            bms_event_2: 2,
            max_cell_voltage: 0.0,
            min_cell_voltage: 0.0,
            max_cell_temp: 0.0,
            min_cell_temp: 0.0,
            bms_fw_update_state: 2,
            cycle_count: 200,
            vbat_inv: 5.4,
            time: UnixTime::now(),
            datalog: Serial::from_str("1234567890").unwrap(),
        }
    }

    pub fn read_input_all() -> lxp::packet::ReadInputAll {
        lxp::packet::ReadInputAll {
            status: 16,
            v_pv_1: 0.0,
            v_pv_2: 0.0,
            v_pv_3: 0.0,
            v_bat: 49.1,
            soc: 55,
            soh: 0,
            internal_fault: 5,
            p_pv: 0,
            p_pv_1: 0,
            p_pv_2: 0,
            p_pv_3: 0,
            p_battery: -813,
            p_charge: 0,
            p_discharge: 813,
            v_ac_r: 246.3,
            v_ac_s: 409.6,
            v_ac_t: 0.0,
            f_ac: 50.02,
            p_inv: 732,
            p_rec: 0,
            pf: 1.0,
            v_eps_r: 246.3,
            v_eps_s: 256.0,
            v_eps_t: 2875.2,
            f_eps: 50.02,
            p_eps: 0,
            s_eps: 0,
            p_grid: -10,
            p_to_grid: 10,
            p_to_user: 0,
            e_pv_day: 0.0,
            e_pv_day_1: 0.0,
            e_pv_day_2: 0.0,
            e_pv_day_3: 0.0,
            e_inv_day: 5.9,
            e_rec_day: 2.2,
            e_chg_day: 2.2,
            e_dischg_day: 7.5,
            e_eps_day: 0.0,
            e_to_grid_day: 0.2,
            e_to_user_day: 3.2,
            v_bus_1: 373.2,
            v_bus_2: 293.5,
            e_pv_all: 4215.8,
            e_pv_all_1: 4215.8,
            e_pv_all_2: 0.0,
            e_pv_all_3: 0.0,
            e_inv_all: 3249.1,
            e_rec_all: 3919.5,
            e_chg_all: 4392.6,
            e_dischg_all: 4092.7,
            e_eps_all: 0.0,
            e_to_grid_all: 979.6,
            e_to_user_all: 5889.8,
            fault_code: 5,
            warning_code: 3,
            t_inner: 49,
            t_rad_1: 36,
            t_rad_2: 37,
            t_bat: 0,
            runtime: 67589346,
            max_chg_curr: 150.0,
            max_dischg_curr: 150.0,
            charge_volt_ref: 53.2,
            dischg_cut_volt: 40.0,
            bat_status_0: 0,
            bat_status_1: 0,
            bat_status_2: 0,
            bat_status_3: 0,
            bat_status_4: 0,
            bat_status_5: 192,
            bat_status_6: 0,
            bat_status_7: 0,
            bat_status_8: 0,
            bat_status_9: 0,
            bat_status_inv: 3,
            bat_count: 6,
            bat_capacity: 0,
            bat_current: 0.0,
            bms_event_1: 1,
            bms_event_2: 2,
            max_cell_voltage: 0.0,
            min_cell_voltage: 0.0,
            max_cell_temp: 0.0,
            min_cell_temp: 0.0,
            bms_fw_update_state: 2,
            cycle_count: 200,
            vbat_inv: 5.4,
            time: UnixTime::now(),
            datalog: Serial::from_str("1234567890").unwrap(),
        }
    }
}

pub fn common_setup() {
    let _ = env_logger::try_init();
}

pub fn unwrap_inverter_channeldata_packet(i: lxp::inverter::ChannelData) -> lxp::packet::Packet {
    if let lxp::inverter::ChannelData::Packet(i) = i {
        return i;
    }
    panic!()
}

pub fn unwrap_influx_channeldata_input_data(i: influx::ChannelData) -> serde_json::Value {
    if let influx::ChannelData::InputData(i) = i {
        return i;
    }
    panic!()
}

pub fn unwrap_database_channeldata_read_input_all(
    i: database::ChannelData,
) -> lxp::packet::ReadInputAll {
    if let database::ChannelData::ReadInputAll(i) = i {
        return *i;
    }
    panic!()
}

pub fn type_of<T>(_: &T) -> &str {
    std::any::type_name::<T>()
}

// Build a frame as sent by the inverter. data is everything from the address to the last value.
pub fn inverter_frame(data: &[u8]) -> Vec<u8> {
    let mut r = vec![161, 26, 2, 0];
    r.extend_from_slice(&(data.len() as u16 + 16).to_le_bytes());
    r.extend_from_slice(&[1, 194]);
    r.extend_from_slice(b"2222222222");
    r.extend_from_slice(&(data.len() as u16 + 2).to_le_bytes());
    r.extend_from_slice(data);
    r.extend_from_slice(&crc16::State::<crc16::MODBUS>::calculate(data).to_le_bytes());
    r
}

// ReadHold/ReadInput reply
pub fn read_reply_frame(function: u8, register: u16, values: &[u8]) -> Vec<u8> {
    let mut data = vec![1, function];
    data.extend_from_slice(b"5555555555");
    data.extend_from_slice(&register.to_le_bytes());
    data.push(values.len() as u8);
    data.extend_from_slice(values);
    inverter_frame(&data)
}

pub fn error_reply_frame(function: u8, register: u16, code: u8) -> Vec<u8> {
    let mut data = vec![1, function | 0x80];
    data.extend_from_slice(b"5555555555");
    data.extend_from_slice(&register.to_le_bytes());
    data.push(code);
    inverter_frame(&data)
}

pub fn translated_data(
    device_function: lxp::packet::DeviceFunction,
    register: u16,
    values: Vec<u8>,
) -> lxp::packet::TranslatedData {
    lxp::packet::TranslatedData {
        datalog: Factory::inverter().datalog(),
        device_function,
        inverter: Factory::inverter().serial(),
        register,
        values,
    }
}

type Requests = std::cell::RefCell<Vec<(tokio::time::Instant, lxp::packet::TranslatedData)>>;

// Pretend to be an inverter that answers everything, taking 100ms each time. Never returns.
// Registers from reject_from upwards don't exist. Other registers have their own number as a value.
pub async fn fake_inverter(channels: &Channels, reject_from: u16, requests: &Requests) {
    use lxp::packet::DeviceFunction::*;

    let mut receiver = channels.to_inverter.subscribe();

    loop {
        let packet = unwrap_inverter_channeldata_packet(receiver.recv().await.unwrap());
        let mut td = match packet {
            Packet::TranslatedData(td) => td,
            _ => panic!("unexpected packet"),
        };

        if td.datalog != Factory::inverter().datalog() {
            continue; // not for us
        }

        requests
            .borrow_mut()
            .push((tokio::time::Instant::now(), td.clone()));

        tokio::time::sleep(std::time::Duration::from_millis(100)).await;

        if td.register >= reject_from {
            td.device_function = match td.device_function {
                ReadHold => ReadHoldError,
                ReadInput => ReadInputError,
                WriteSingle => WriteSingleError,
                _ => WriteMultiError,
            };
            td.values = vec![2];
        } else if matches!(td.device_function, ReadHold | ReadInput) {
            let count = Utils::u16ify(&td.values, 0);
            td.values = (td.register..td.register + count)
                .flat_map(|r| r.to_le_bytes())
                .collect();
        }

        channels
            .from_inverter
            .send(lxp::inverter::ChannelData::Packet(Packet::TranslatedData(
                td,
            )))
            .unwrap();
    }
}
