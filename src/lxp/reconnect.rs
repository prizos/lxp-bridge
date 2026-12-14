use std::time::Duration;

// Decides whether we may reconnect after losing a connection. Dataloggers can leak a little each
// time something connects, until even their web interface stops working. So we only try once, and
// if that doesn't fix it, a human has to look at it.
#[derive(Default)]
pub struct Reconnect {
    used: bool,
}

impl Reconnect {
    // A connection has to keep receiving packets for this long before we're allowed another
    // reconnect. Otherwise an inverter which keeps dropping us would be reconnected to forever.
    pub const RECOVERED: Duration = Duration::from_secs(900);

    // healthy_for is the time from connecting to the last packet received, so doesn't include any
    // silence at the end. Zero if we never connected, or never received anything.
    pub fn allowed(&mut self, healthy_for: Duration) -> bool {
        if healthy_for >= Self::RECOVERED {
            self.used = false;
        }

        !std::mem::replace(&mut self.used, true)
    }
}
