mod common;
use common::*;

#[tokio::test]
#[cfg_attr(not(feature = "mocks"), ignore)]
async fn handles_missing_read_input() {
    let mut read_inputs = lxp::packet::ReadInputs::default();
    read_inputs.set_read_input_1(Factory::read_input_1());
    assert_eq!(read_inputs.to_input_all(), None);

    read_inputs.set_read_input_2(Factory::read_input_2());
    assert_eq!(read_inputs.to_input_all(), None);

    read_inputs.set_read_input_3(Factory::read_input_3());
    assert_eq!(read_inputs.to_input_all(), Some(Factory::read_input_all()));

    let mut read_inputs = lxp::packet::ReadInputs::default();
    read_inputs.set_read_input_3(Factory::read_input_3());
    assert_eq!(read_inputs.to_input_all(), None);
}

// Temperatures and battery current are signed: -5°C is 0xfffb, not 65531°C.
#[test]
fn signed_values() {
    let mut values = vec![0_u8; 254];
    let mut set = |register: usize, value: i16| {
        let bytes = value.to_le_bytes();
        values[register * 2] = bytes[0];
        values[register * 2 + 1] = bytes[1];
    };
    set(64, -5); // t_inner
    set(65, -6); // t_rad_1
    set(66, -7); // t_rad_2
    set(67, -8); // t_bat
    set(98, -1234); // bat_current, 0.01A
    set(103, -25); // max_cell_temp, 0.1°C
    set(104, -35); // min_cell_temp
                   // two strings at their maximum, which used to overflow p_pv
    set(7, -1); // p_pv_1 = 65535
    set(8, -1); // p_pv_2

    let td = lxp::packet::TranslatedData {
        datalog: Factory::inverter().datalog(),
        device_function: lxp::packet::DeviceFunction::ReadInput,
        inverter: Factory::inverter().serial(),
        register: 0,
        values,
    };

    match td.read_input().unwrap() {
        lxp::packet::ReadInput::ReadInputAll(r) => {
            assert_eq!((r.t_inner, r.t_rad_1, r.t_rad_2, r.t_bat), (-5, -6, -7, -8));
            assert_eq!(r.bat_current, -12.34);
            assert_eq!(r.max_cell_temp, -2.5);
            assert_eq!(r.min_cell_temp, -3.5);
            assert_eq!(r.p_pv, 131070);
        }
        _ => panic!("not a ReadInputAll"),
    }
}
