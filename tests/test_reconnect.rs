use lxp_bridge::lxp::reconnect::Reconnect;
use std::time::Duration;

#[test]
fn only_allowed_once() {
    let mut reconnect = Reconnect::default();
    assert!(reconnect.allowed(Duration::ZERO));
    assert!(!reconnect.allowed(Duration::ZERO));
    assert!(!reconnect.allowed(Duration::ZERO));
}

#[test]
fn allowed_again_after_being_healthy() {
    let nearly = Reconnect::RECOVERED - Duration::from_secs(1);

    let mut reconnect = Reconnect::default();
    for _ in 0..10 {
        assert!(reconnect.allowed(Reconnect::RECOVERED));
    }
    assert!(!reconnect.allowed(nearly));
}
