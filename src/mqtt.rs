use crate::prelude::*;

use rumqttc::{AsyncClient, Event, EventLoop, Incoming, LastWill, MqttOptions, Publish, QoS};

// Message {{{
#[derive(Eq, PartialEq, Debug, Clone)]
pub struct Message {
    pub topic: String,
    pub retain: bool,
    pub payload: String,
}

pub enum TargetInverter {
    Serial(Serial),
    All,
}

impl Message {
    pub fn for_param(rp: lxp::packet::ReadParam) -> Result<Vec<Message>> {
        let mut r = Vec::new();

        for (register, value) in rp.pairs() {
            r.push(mqtt::Message {
                topic: format!("{}/param/{}", rp.datalog, register),
                retain: true,
                payload: serde_json::to_string(&value)?,
            });
        }

        Ok(r)
    }

    pub fn for_hold(td: lxp::packet::TranslatedData) -> Result<Vec<Message>> {
        let mut r = Vec::new();

        for (register, value) in td.pairs() {
            r.push(mqtt::Message {
                topic: format!("{}/hold/{}", td.datalog, register),
                retain: true,
                payload: serde_json::to_string(&value)?,
            });

            if register == 21 {
                let bits = lxp::packet::Register21Bits::new(value);
                r.push(mqtt::Message {
                    topic: format!("{}/hold/{}/bits", td.datalog, register),
                    retain: true,
                    payload: serde_json::to_string(&bits)?,
                });
            }

            if register == 110 {
                let bits = lxp::packet::Register110Bits::new(value);
                r.push(mqtt::Message {
                    topic: format!("{}/hold/{}/bits", td.datalog, register),
                    retain: true,
                    payload: serde_json::to_string(&bits)?,
                });
            }
        }

        Ok(r)
    }

    pub fn for_input_all(
        inputs: &lxp::packet::ReadInputAll,
        datalog: lxp::inverter::Serial,
    ) -> Result<Message> {
        Ok(mqtt::Message {
            topic: format!("{}/inputs/all", datalog),
            retain: false,
            payload: serde_json::to_string(&inputs)?,
        })
    }

    pub fn for_input(
        td: lxp::packet::TranslatedData,
        publish_individual: bool,
    ) -> Result<Vec<Message>> {
        use lxp::packet::ReadInput;

        let mut r = Vec::new();

        // the parsed ones are what the HA Status/Fault/Warning sensors show, so always publish them
        {
            let mut fault_code_registers_seen = false;
            let mut fault_code = 0;
            let mut warning_code_registers_seen = false;
            let mut warning_code = 0;

            for (register, value) in td.pairs() {
                if publish_individual {
                    r.push(mqtt::Message {
                        topic: format!("{}/input/{}", td.datalog, register),
                        retain: false,
                        payload: serde_json::to_string(&value)?,
                    });
                }

                if register == 0 {
                    r.push(mqtt::Message {
                        topic: format!("{}/input/{}/parsed", td.datalog, register),
                        retain: false,
                        payload: lxp::packet::StatusString::from_value(value).to_owned(),
                    });
                }

                if register == 60 {
                    fault_code |= value as u32;
                    fault_code_registers_seen = true;
                }
                if register == 61 {
                    fault_code |= (value as u32) << 16;
                    fault_code_registers_seen = true;
                }

                if register == 62 {
                    warning_code |= value as u32;
                    warning_code_registers_seen = true;
                }
                if register == 63 {
                    warning_code |= (value as u32) << 16;
                    warning_code_registers_seen = true;
                }
            }

            if warning_code_registers_seen {
                r.push(mqtt::Message {
                    topic: format!("{}/input/warning_code/parsed", td.datalog),
                    retain: false,
                    payload: lxp::packet::WarningCodeString::from_value(warning_code).to_owned(),
                });
            }

            if fault_code_registers_seen {
                r.push(mqtt::Message {
                    topic: format!("{}/input/fault_code/parsed", td.datalog),
                    retain: false,
                    payload: lxp::packet::FaultCodeString::from_value(fault_code).to_owned(),
                });
            }
        }

        match td.read_input() {
            Ok(ReadInput::ReadInputAll(r_all)) => r.push(mqtt::Message {
                topic: format!("{}/inputs/all", td.datalog),
                retain: false,
                payload: serde_json::to_string(&r_all)?,
            }),
            Ok(ReadInput::ReadInput1(r1)) => r.push(mqtt::Message {
                topic: format!("{}/inputs/1", td.datalog),
                retain: false,
                payload: serde_json::to_string(&r1)?,
            }),
            Ok(ReadInput::ReadInput2(r2)) => r.push(mqtt::Message {
                topic: format!("{}/inputs/2", td.datalog),
                retain: false,
                payload: serde_json::to_string(&r2)?,
            }),
            Ok(ReadInput::ReadInput3(r3)) => r.push(mqtt::Message {
                topic: format!("{}/inputs/3", td.datalog),
                retain: false,
                payload: serde_json::to_string(&r3)?,
            }),
            Err(x) => warn!("ignoring {:?}", x),
        }

        Ok(r)
    }

    pub fn to_command(&self, inverter: config::Inverter) -> Result<Command> {
        use Command::*;

        let (_datalog, parts) = self.split_cmd_topic()?;

        let r = match parts[..] {
            ["read", "inputs", "1"] => ReadInputs(inverter, 1),
            ["read", "inputs", "2"] => ReadInputs(inverter, 2),
            ["read", "inputs", "3"] => ReadInputs(inverter, 3),
            ["read", "input", register] => {
                ReadInput(inverter, register.parse()?, self.payload_int_or_1()?)
            }
            ["read", "hold", register] => {
                ReadHold(inverter, register.parse()?, self.payload_int_or_1()?)
            }
            ["read", "param", register] => ReadParam(inverter, register.parse()?),
            ["read", "ac_charge", num] => ReadAcChargeTime(inverter, num.parse()?),
            ["read", "ac_first", num] => ReadAcFirstTime(inverter, num.parse()?),
            ["read", "charge_priority", num] => ReadChargePriorityTime(inverter, num.parse()?),
            ["read", "forced_discharge", num] => ReadForcedDischargeTime(inverter, num.parse()?),
            ["set", "hold", register] => SetHold(inverter, register.parse()?, self.payload_int()?),
            ["set", "param", register] => {
                WriteParam(inverter, register.parse()?, self.payload_int()?)
            }
            ["set", "ac_charge"] => AcCharge(inverter, self.payload_bool()?),
            ["set", "ac_charge", num] => {
                SetAcChargeTime(inverter, num.parse()?, self.payload_start_end_time()?)
            }
            ["set", "ac_first", num] => {
                SetAcFirstTime(inverter, num.parse()?, self.payload_start_end_time()?)
            }
            ["set", "charge_priority"] => ChargePriority(inverter, self.payload_bool()?),
            ["set", "charge_priority", num] => {
                SetChargePriorityTime(inverter, num.parse()?, self.payload_start_end_time()?)
            }
            ["set", "forced_discharge"] => ForcedDischarge(inverter, self.payload_bool()?),
            ["set", "forced_discharge", num] => {
                SetForcedDischargeTime(inverter, num.parse()?, self.payload_start_end_time()?)
            }
            ["set", "charge_rate_pct"] => ChargeRate(inverter, self.payload_percent()?),
            ["set", "discharge_rate_pct"] => DischargeRate(inverter, self.payload_percent()?),
            ["set", "ac_charge_rate_pct"] => AcChargeRate(inverter, self.payload_percent()?),

            ["set", "ac_charge_soc_limit_pct"] => {
                AcChargeSocLimit(inverter, self.payload_percent()?)
            }

            ["set", "discharge_cutoff_soc_limit_pct"] => {
                DischargeCutoffSocLimit(inverter, self.payload_percent()?)
            }

            [..] => bail!("unhandled: {:?}", self),
        };

        Ok(r)
    }

    // given a cmd Message, return the datalog it is intended for.
    //
    // eg cmd/AB12345678/set/ac_charge => (AB12345678, ['set', 'ac_charge'])
    pub fn split_cmd_topic(&self) -> Result<(TargetInverter, Vec<&str>)> {
        let parts: Vec<&str> = self.topic.split('/').collect();

        // bail if the topic is too short to handle.
        // this *shouldn't* happen as our subscribe is for lxp/cmd/{datalog}/#
        if parts.len() < 2 {
            bail!("ignoring badly formed MQTT topic: {}", self.topic);
        }

        // parts[0] should be cmd
        let datalog = parts[1];
        let rest = parts[2..].to_vec();

        if datalog == "all" {
            Ok((TargetInverter::All, rest))
        } else {
            let serial = Serial::from_str(datalog)?;
            Ok((TargetInverter::Serial(serial), rest))
        }
    }

    // not entirely happy with this return type but it avoids needing to expose a struct for now
    fn payload_start_end_time(&self) -> Result<[u8; 4]> {
        use serde::Deserialize;
        #[derive(Deserialize)]
        struct StartEndTime {
            start: String,
            end: String,
        }

        // {"start":"20:00", "end":"21:00"} -> [20, 0, 21, 0]
        let t = serde_json::from_str::<StartEndTime>(&self.payload)?;
        // split on : then make u8s to return in an array
        let start: Vec<&str> = t.start.split(':').collect();
        let end: Vec<&str> = t.end.split(':').collect();
        if start.len() != 2 || end.len() != 2 {
            bail!("badly formatted time, use HH:MM")
        }
        let r: [u8; 4] = [
            start[0].parse()?,
            start[1].parse()?,
            end[0].parse()?,
            end[1].parse()?,
        ];
        if r[0] > 23 || r[2] > 23 || r[1] > 59 || r[3] > 59 {
            bail!("time out of range, use 00:00 to 23:59: {}", self.payload)
        }
        Ok(r)
    }

    fn payload_percent(&self) -> Result<u16> {
        let pct = self.payload_int()?;
        if pct > 100 {
            bail!("payload_percent: {} is more than 100", pct);
        }
        Ok(pct)
    }

    fn payload_int_or_1(&self) -> Result<u16> {
        self.payload_int().or(Ok(1))
    }

    fn payload_int(&self) -> Result<u16> {
        self.payload
            .trim()
            .parse()
            .map_err(|err| anyhow!("payload_int: {}", err))
    }

    // Anything not clearly on or off is an error rather than off: these switch things like AC
    // charging, so a typo mustn't silently turn one off.
    fn payload_bool(&self) -> Result<bool> {
        match self.payload.trim().to_ascii_lowercase().as_str() {
            "1" | "t" | "true" | "on" | "y" | "yes" => Ok(true),
            "0" | "f" | "false" | "off" | "n" | "no" => Ok(false),
            _ => bail!(
                "payload_bool: {:?} is not one of true/false, on/off, yes/no, 1/0",
                self.payload
            ),
        }
    }
} // }}}

#[derive(Eq, PartialEq, Debug, Clone)]
pub enum ChannelData {
    Message(Message),
    Shutdown,
}

pub type Sender = broadcast::Sender<ChannelData>;

pub struct Mqtt {
    config: ConfigWrapper,
    channels: Channels,
    // the last connection state of each inverter, by topic, to publish again after reconnecting
    // to a broker which may have forgotten them; HA availability depends on them
    states: RefCell<std::collections::HashMap<String, String>>,
}

impl Mqtt {
    pub fn new(config: ConfigWrapper, channels: Channels) -> Self {
        Self {
            config,
            channels,
            states: Default::default(),
        }
    }

    pub async fn start(&self) -> Result<()> {
        let c = &self.config;

        if !c.mqtt().enabled() {
            info!("mqtt disabled, skipping");
            return Ok(());
        }

        let client_id = c.mqtt().client_id();
        let mut options = MqttOptions::new(&client_id, c.mqtt().host(), c.mqtt().port());

        let will = LastWill {
            topic: self.lwt_topic(),
            message: bytes::Bytes::from("offline"),
            qos: QoS::AtLeastOnce,
            retain: true,
        };
        options.set_last_will(will);

        options.set_keep_alive(std::time::Duration::from_secs(60));
        if let (Some(u), Some(p)) = (c.mqtt().username(), c.mqtt().password()) {
            options.set_credentials(u, p);
        }

        info!(
            "initializing mqtt at {}:{} as {}",
            c.mqtt().host(),
            c.mqtt().port(),
            client_id
        );

        let (client, eventloop) = AsyncClient::new(options, 10);

        let connected = tokio::sync::Notify::new();

        // sender is the one which is told to shut down; the others would carry on forever
        let setup_client = client.clone();
        tokio::select! {
            r = async {
                futures::try_join!(
                    self.setup_on_connect(setup_client, &connected),
                    self.receiver(eventloop, &connected),
                )
            } => r.map(|_| ()),
            r = self.sender(client) => r,
        }
    }

    pub fn stop(&self) {
        let _ = self.channels.from_mqtt.send(ChannelData::Shutdown);
        let _ = self.channels.to_mqtt.send(ChannelData::Shutdown);
    }

    // The broker forgets our subscriptions when we disconnect, so this needs doing every time.
    // It can't be done by receiver, as that has to keep polling for client to make progress.
    async fn setup_on_connect(
        &self,
        client: AsyncClient,
        connected: &tokio::sync::Notify,
    ) -> Result<()> {
        loop {
            connected.notified().await;
            self.setup(&client).await?;
        }
    }

    async fn setup(&self, client: &AsyncClient) -> Result<()> {
        client
            .publish(self.lwt_topic(), QoS::AtLeastOnce, true, "online")
            .await?;

        let states = self.states.borrow().clone();
        for (topic, payload) in states {
            client
                .publish(topic, QoS::AtLeastOnce, true, payload)
                .await?;
        }

        client
            .subscribe(
                format!("{}/cmd/all/#", self.config.mqtt().namespace()),
                QoS::AtMostOnce,
            )
            .await?;

        for inverter in self.config.enabled_inverters() {
            client
                .subscribe(
                    format!(
                        "{}/cmd/{}/#",
                        self.config.mqtt().namespace(),
                        inverter.datalog()
                    ),
                    QoS::AtMostOnce,
                )
                .await?;

            if self.config.mqtt().homeassistant().enabled() {
                let ha = home_assistant::Config::new(&inverter, &self.config.mqtt());
                for msg in ha.all()?.into_iter() {
                    let _ = client
                        .publish(&msg.topic, QoS::AtLeastOnce, msg.retain, msg.payload)
                        .await;
                }
            }
        }

        Ok(())
    }

    // mqtt -> coordinator
    async fn receiver(
        &self,
        mut eventloop: EventLoop,
        connected: &tokio::sync::Notify,
    ) -> Result<()> {
        loop {
            // poll() must be left to finish: dropping it part way through (eg with a timeout)
            // abandons any connection attempt in progress, so a broker which takes a while to
            // reply would never be connected to
            match eventloop.poll().await {
                Ok(Event::Incoming(Incoming::Publish(publish))) => {
                    self.handle_message(publish)?;
                }
                Ok(Event::Incoming(Incoming::ConnAck(_))) => {
                    info!("mqtt connected");
                    connected.notify_one();
                }
                Err(e) => {
                    // should automatically reconnect on next poll()..
                    error!("{}", e);
                    info!("reconnecting in 5s");
                    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                }
                _ => {} // keepalives etc
            }
        }
    }

    pub fn handle_message(&self, publish: Publish) -> Result<()> {
        // remove the namespace, including the first /
        // doing it this way means we don't break if namespace happens to contain a /
        let topic = publish.topic[self.config.mqtt().namespace().len() + 1..].to_owned();

        let payload = match String::from_utf8(publish.payload.to_vec()) {
            Ok(payload) => payload,
            Err(err) => {
                // must not be fatal; if this was a retained message we'd get it again on restart
                error!("ignoring message on {}: {}", publish.topic, err);
                return Ok(());
            }
        };

        let message = Message {
            topic,
            retain: publish.retain,
            payload,
        };
        debug!("RX: {:?}", message);
        if self
            .channels
            .from_mqtt
            .send(ChannelData::Message(message))
            .is_err()
        {
            bail!("send(from_mqtt) failed - channel closed?");
        }

        Ok(())
    }

    // coordinator -> mqtt
    async fn sender(&self, client: AsyncClient) -> Result<()> {
        use ChannelData::*;

        let mut receiver = self.channels.to_mqtt.subscribe();

        loop {
            match Channels::recv(&mut receiver, "to_mqtt").await? {
                Shutdown => break,
                Message(message) => {
                    let topic = format!("{}/{}", self.config.mqtt().namespace(), message.topic);
                    if message.retain && message.topic.ends_with("/connection") {
                        self.states
                            .borrow_mut()
                            .insert(topic.clone(), message.payload.clone());
                    }
                    info!("publishing: {} = {}", topic, message.payload);
                    let _ = client
                        .publish(&topic, QoS::AtLeastOnce, message.retain, message.payload)
                        .await
                        .map_err(|err| error!("publish {} failed: {:?} .. skipping", topic, err));
                }
            }
        }

        info!("sender loop exiting");

        Ok(())
    }

    fn lwt_topic(&self) -> String {
        format!("{}/LWT", self.config.mqtt().namespace())
    }
}
