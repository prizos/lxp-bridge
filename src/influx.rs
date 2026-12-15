use crate::prelude::*;

use chrono::TimeZone;
use rinfluxdb::line_protocol::{r#async::Client, ClientError, LineBuilder};

static INPUTS_MEASUREMENT: &str = "inputs";

const SEND_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

#[derive(Eq, PartialEq, Clone, Debug)]
pub enum ChannelData {
    InputData(serde_json::Value),
    Shutdown,
}

pub type Sender = broadcast::Sender<ChannelData>;

pub struct Influx {
    config: ConfigWrapper,
    channels: Channels,
}

impl Influx {
    pub fn new(config: ConfigWrapper, channels: Channels) -> Self {
        Self { config, channels }
    }

    pub async fn start(&self) -> Result<()> {
        if !self.config.influx().enabled() {
            info!("influx disabled, skipping");
            return Ok(());
        }

        info!("initializing influx at {}", self.config.influx().url());

        let client = {
            let config = self.config.influx();
            let url = reqwest::Url::parse(config.url())?;
            let credentials = match (config.username(), config.password()) {
                (Some(u), Some(p)) => Some((u, p)),
                _ => None,
            };

            Client::new(url, credentials)?
        };

        futures::try_join!(self.sender(client))?;

        info!("influx loop exiting");

        Ok(())
    }

    pub fn stop(&self) {
        let _ = self.channels.to_influx.send(ChannelData::Shutdown);
    }

    async fn sender(&self, client: Client) -> Result<()> {
        use ChannelData::*;

        let mut receiver = self.channels.to_influx.subscribe();

        loop {
            let mut line = LineBuilder::new(INPUTS_MEASUREMENT);

            match Channels::recv(&mut receiver, "to_influx").await? {
                Shutdown => break,
                InputData(data) => {
                    for (key, value) in data.as_object().unwrap() {
                        let key = key.to_string();

                        line = if key == "time" {
                            let value = value.as_i64().unwrap_or_else(|| {
                                panic!("cannot represent {value} as i64 for {key}")
                            });
                            line.set_timestamp(chrono::Utc.timestamp_opt(value, 0).unwrap())
                        } else if key == "datalog" {
                            let value = value.as_str().unwrap_or_else(|| {
                                panic!("cannot represent {value} as str for {key}")
                            });
                            line.insert_tag(key, value)
                        } else if value.is_f64() {
                            let value = value.as_f64().unwrap_or_else(|| {
                                panic!("cannot represent {value} as f64 for {key}")
                            });
                            line.insert_field(key, value)
                        } else {
                            // can't be anything other than int
                            let value = value.as_i64().unwrap_or_else(|| {
                                panic!("cannot represent {value} as i64 for {key}")
                            });
                            line.insert_field(key, value)
                        }
                    }

                    let lines = vec![line.build()];

                    loop {
                        // a server that accepts the connection but never answers would otherwise
                        // stop us sending anything else, without saying so
                        let err = match tokio::time::timeout(
                            SEND_TIMEOUT,
                            client.send(&self.database(), &lines),
                        )
                        .await
                        {
                            Ok(Ok(())) => break,
                            Ok(Err(ClientError::FieldTypeConflict)) => {
                                // retrying would hold up everything after it, forever
                                error!("push failed: field type conflict - discarding {:?}", lines);
                                break;
                            }
                            Ok(Err(err)) => anyhow!("{:?}", err),
                            Err(_) => anyhow!("no reply within {}s", SEND_TIMEOUT.as_secs()),
                        };
                        error!("push failed: {} - retrying in 10s", err);
                        tokio::time::sleep(std::time::Duration::from_secs(10)).await;
                    }
                }
            }
        }

        info!("sender loop exiting");

        Ok(())
    }

    fn database(&self) -> String {
        self.config.influx().database().to_string()
    }
}
