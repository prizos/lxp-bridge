use crate::prelude::*;

pub mod command_queue;
pub mod commands;

use command_queue::{CommandQueue, Popped};
use lxp::packet::{DeviceFunction, TcpFunction};

#[derive(Eq, PartialEq, Debug, Clone)]
pub enum ChannelData {
    Shutdown,
}

type CommandQueues = std::collections::HashMap<Serial, CommandQueue>;
pub type InputsStore = std::collections::HashMap<Serial, lxp::packet::ReadInputs>;

pub struct Coordinator {
    config: ConfigWrapper,
    channels: Channels,
}

impl Coordinator {
    pub fn new(config: ConfigWrapper, channels: Channels) -> Self {
        Self { config, channels }
    }

    pub async fn start(&self) -> Result<()> {
        futures::try_join!(
            self.inverter_receiver(),
            self.connected_receiver(),
            self.mqtt_receiver()
        )?;

        Ok(())
    }

    pub fn stop(&self) {
        let _ = self
            .channels
            .from_inverter
            .send(lxp::inverter::ChannelData::Shutdown);

        let _ = self.channels.from_mqtt.send(mqtt::ChannelData::Shutdown);
    }

    async fn mqtt_receiver(&self) -> Result<()> {
        // One queue per datalog, so that one being slow or offline doesn't delay the others
        let mut queues = CommandQueues::new();
        for inverter in self.config.enabled_inverters() {
            queues.entry(inverter.datalog()).or_default();
        }

        let workers = queues
            .iter()
            .map(|(datalog, queue)| self.run_commands(*datalog, queue));

        futures::join!(
            self.queue_commands(&queues),
            futures::future::join_all(workers)
        )
        .0
    }

    // Keep taking commands from MQTT even when the inverter is slow, so we know how old they are.
    async fn queue_commands(&self, queues: &CommandQueues) -> Result<()> {
        let mut receiver = self.channels.from_mqtt.subscribe();

        let result = loop {
            match Channels::recv(&mut receiver, "from_mqtt").await {
                Ok(mqtt::ChannelData::Shutdown) => break Ok(()),
                Ok(mqtt::ChannelData::Message(message)) => {
                    if let Err(err) = self.queue_command(queues, message) {
                        error!("{:?}", err);
                    }
                }
                Err(err) => break Err(err),
            }
        };

        queues.values().for_each(CommandQueue::close);

        result
    }

    fn queue_command(&self, queues: &CommandQueues, message: mqtt::Message) -> Result<()> {
        // A retained command is one somebody published at some point in the past, not a request
        // now. The broker sends it again every time we (re)connect, so acting on it would repeat
        // an old change, possibly long after it was wanted.
        if message.retain {
            warn!(
                "ignoring retained command, publish commands without the retain flag: {:?}",
                message
            );
            return Ok(());
        }

        let mut datalogs: Vec<Serial> = Vec::new();
        for inverter in self.config.inverters_for_message(&message)? {
            if !datalogs.contains(&inverter.datalog()) {
                datalogs.push(inverter.datalog());
            }
        }

        if matches!(message.split_cmd_topic()?.1[..], ["reset_fault"]) {
            self.reset_faults(datalogs);
            return Ok(());
        }

        for datalog in datalogs {
            if let Some(queue) = queues.get(&datalog) {
                if let Err(message) = queue.push(message.clone()) {
                    self.fail_message(&message, datalog, "too many commands waiting");
                }
            }
        }

        Ok(())
    }

    // Not queued like other commands, as those have to wait for the inverter.
    fn reset_faults(&self, datalogs: Vec<Serial>) {
        for datalog in datalogs {
            // an error only means that nothing is connected or in a fault state
            let _ = self
                .channels
                .to_inverter
                .send(lxp::inverter::ChannelData::ResetFault(datalog));
        }
    }

    async fn run_commands(&self, datalog: Serial, queue: &CommandQueue) {
        while let Some(popped) = queue.pop().await {
            match popped {
                Popped::Ready(message) => self.process_message(message, datalog).await,
                Popped::Expired(message) => self.fail_message(&message, datalog, "waited too long"),
            }
        }
    }

    // Parse a message into a command for each inverter on this datalog; normally only one.
    fn commands_for(&self, message: &mqtt::Message, datalog: Serial) -> Vec<Command> {
        self.config
            .inverters_for_message(message)
            .unwrap_or_default()
            .into_iter()
            .filter(|inverter| inverter.datalog() == datalog)
            .filter_map(|inverter| {
                let datalog = inverter.datalog();
                message
                    .to_command(inverter)
                    .map_err(|err| {
                        // say so, rather than leave whoever sent it waiting for a reply
                        error!("{:?}", err);
                        if let Ok((_, parts)) = message.split_cmd_topic() {
                            self.send_result(
                                format!("result/{}/{}", datalog, parts.join("/")),
                                false,
                            );
                        }
                    })
                    .ok()
            })
            .collect()
    }

    // Report failure for a command without trying to do it.
    fn fail_message(&self, message: &mqtt::Message, datalog: Serial, reason: &str) {
        warn!(
            "inverter {}: not running command, {}: {:?}",
            datalog, reason, message
        );

        for command in self.commands_for(message, datalog) {
            self.send_result(command.to_result_topic(), false);
        }
    }

    async fn process_message(&self, message: mqtt::Message, datalog: Serial) {
        for command in self.commands_for(&message, datalog) {
            debug!("parsed command {:?}", command);

            let topic = command.to_result_topic();
            let result = self.process_command(command).await;

            if let Err(err) = &result {
                error!("{} failed: {}", topic, err);
            }

            self.send_result(topic, result.is_ok());
        }
    }

    fn send_result(&self, topic: String, ok: bool) {
        let reply = mqtt::ChannelData::Message(mqtt::Message {
            topic,
            retain: false,
            payload: if ok { "OK" } else { "FAIL" }.to_string(),
        });

        if self.channels.to_mqtt.send(reply).is_err() {
            error!("send(to_mqtt) failed - channel closed?");
        }
    }

    async fn process_command(&self, command: Command) -> Result<()> {
        use commands::time_register_ops::Action;
        use lxp::packet::{Register, RegisterBit};
        use Command::*;

        match command {
            ReadInputs(inverter, 1) => self.read_inputs(inverter, 0_u16, 40).await,
            ReadInputs(inverter, 2) => self.read_inputs(inverter, 40_u16, 40).await,
            ReadInputs(inverter, 3) => self.read_inputs(inverter, 80_u16, 40).await,
            ReadInputs(_, _) => unreachable!(),
            ReadInput(inverter, register, count) => {
                self.read_inputs(inverter, register, count).await
            }
            ReadHold(inverter, register, count) => self.read_hold(inverter, register, count).await,
            ReadParam(inverter, register) => self.read_param(inverter, register).await,
            ReadAcChargeTime(inverter, num) => {
                self.read_time_register(inverter, Action::AcCharge(num))
                    .await
            }
            ReadAcFirstTime(inverter, num) => {
                self.read_time_register(inverter, Action::AcFirst(num))
                    .await
            }
            ReadChargePriorityTime(inverter, num) => {
                self.read_time_register(inverter, Action::ChargePriority(num))
                    .await
            }
            ReadForcedDischargeTime(inverter, num) => {
                self.read_time_register(inverter, Action::ForcedDischarge(num))
                    .await
            }
            SetHold(inverter, register, value) => self.set_hold(inverter, register, value).await,
            WriteParam(inverter, register, value) => {
                self.write_param(inverter, register, value).await
            }
            SetAcChargeTime(inverter, num, values) => {
                self.set_time_register(inverter, Action::AcCharge(num), values)
                    .await
            }
            SetAcFirstTime(inverter, num, values) => {
                self.set_time_register(inverter, Action::AcFirst(num), values)
                    .await
            }
            SetChargePriorityTime(inverter, num, values) => {
                self.set_time_register(inverter, Action::ChargePriority(num), values)
                    .await
            }
            SetForcedDischargeTime(inverter, num, values) => {
                self.set_time_register(inverter, Action::ForcedDischarge(num), values)
                    .await
            }
            AcCharge(inverter, enable) => {
                self.update_hold(
                    inverter,
                    Register::Register21,
                    RegisterBit::AcChargeEnable,
                    enable,
                )
                .await
            }
            ChargePriority(inverter, enable) => {
                self.update_hold(
                    inverter,
                    Register::Register21,
                    RegisterBit::ChargePriorityEnable,
                    enable,
                )
                .await
            }

            ForcedDischarge(inverter, enable) => {
                self.update_hold(
                    inverter,
                    Register::Register21,
                    RegisterBit::ForcedDischargeEnable,
                    enable,
                )
                .await
            }
            ChargeRate(inverter, pct) => {
                self.set_hold(inverter, Register::ChargePowerPercentCmd, pct)
                    .await
            }
            DischargeRate(inverter, pct) => {
                self.set_hold(inverter, Register::DischgPowerPercentCmd, pct)
                    .await
            }

            AcChargeRate(inverter, pct) => {
                self.set_hold(inverter, Register::AcChargePowerCmd, pct)
                    .await
            }

            AcChargeSocLimit(inverter, pct) => {
                self.set_hold(inverter, Register::AcChargeSocLimit, pct)
                    .await
            }

            DischargeCutoffSocLimit(inverter, pct) => {
                self.set_hold(inverter, Register::DischgCutOffSocEod, pct)
                    .await
            }
        }
    }

    async fn read_inputs<U>(
        &self,
        inverter: config::Inverter,
        register: U,
        count: u16,
    ) -> Result<()>
    where
        U: Into<u16>,
    {
        commands::read_inputs::ReadInputs::new(
            self.channels.clone(),
            inverter.clone(),
            register,
            count,
        )
        .run()
        .await?;

        Ok(())
    }

    async fn read_hold<U>(&self, inverter: config::Inverter, register: U, count: u16) -> Result<()>
    where
        U: Into<u16>,
    {
        commands::read_hold::ReadHold::new(
            self.channels.clone(),
            inverter.clone(),
            register,
            count,
        )
        .run()
        .await?;

        Ok(())
    }

    async fn read_param<U>(&self, inverter: config::Inverter, register: U) -> Result<()>
    where
        U: Into<u16>,
    {
        commands::read_param::ReadParam::new(self.channels.clone(), inverter.clone(), register)
            .run()
            .await?;

        Ok(())
    }

    async fn read_time_register(
        &self,
        inverter: config::Inverter,
        action: commands::time_register_ops::Action,
    ) -> Result<()> {
        commands::time_register_ops::ReadTimeRegister::new(
            self.channels.clone(),
            inverter.clone(),
            action,
        )
        .run()
        .await
    }

    async fn write_param<U>(
        &self,
        inverter: config::Inverter,
        register: U,
        value: u16,
    ) -> Result<()>
    where
        U: Into<u16>,
    {
        commands::write_param::WriteParam::new(
            self.channels.clone(),
            inverter.clone(),
            register,
            value,
        )
        .run()
        .await?;

        Ok(())
    }

    async fn set_time_register(
        &self,
        inverter: config::Inverter,
        action: commands::time_register_ops::Action,
        values: [u8; 4],
    ) -> Result<()> {
        commands::time_register_ops::SetTimeRegister::new(
            self.channels.clone(),
            inverter.clone(),
            action,
            values,
        )
        .run()
        .await
    }

    async fn set_hold<U>(&self, inverter: config::Inverter, register: U, value: u16) -> Result<()>
    where
        U: Into<u16>,
    {
        commands::set_hold::SetHold::new(self.channels.clone(), inverter.clone(), register, value)
            .run()
            .await?;

        Ok(())
    }

    async fn update_hold<U>(
        &self,
        inverter: config::Inverter,
        register: U,
        bit: lxp::packet::RegisterBit,
        enable: bool,
    ) -> Result<()>
    where
        U: Into<u16>,
    {
        commands::update_hold::UpdateHold::new(
            self.channels.clone(),
            inverter.clone(),
            register,
            bit,
            enable,
        )
        .run()
        .await?;

        Ok(())
    }

    async fn inverter_receiver(&self) -> Result<()> {
        use lxp::inverter::ChannelData::*;

        let mut receiver = self.channels.from_inverter.subscribe();

        let mut inputs_store = InputsStore::new();

        loop {
            match Channels::recv(&mut receiver, "from_inverter").await? {
                Packet(packet) => {
                    // one bad packet, or somewhere to send it being unavailable, must not stop us
                    if let Err(e) = self
                        .process_inverter_packet(packet, &mut inputs_store)
                        .await
                    {
                        error!("{}", e);
                    }
                }
                // see connected_receiver
                Connected(_) => {}
                // this loop holds no state so doesn't care about inverter disconnects
                Disconnect(_) => {}
                ResetFault(_) => {} // never sent to this channel
                Shutdown => break,
            }
        }

        Ok(())
    }

    // Separate to inverter_receiver as inverter_connected can take a while, and we still want to
    // process packets while it is running.
    async fn connected_receiver(&self) -> Result<()> {
        use lxp::inverter::ChannelData::*;

        let mut receiver = self.channels.from_inverter.subscribe();

        loop {
            match Channels::recv(&mut receiver, "connected").await? {
                Connected(serial) => {
                    if let Err(e) = self.inverter_connected(serial).await {
                        error!("{}", e);
                    }
                }
                Packet(_) | Disconnect(_) | ResetFault(_) => {}
                Shutdown => break,
            }
        }

        Ok(())
    }

    async fn process_inverter_packet(
        &self,
        packet: lxp::packet::Packet,
        inputs_store: &mut InputsStore,
    ) -> Result<()> {
        debug!("RX: {:?}", packet);

        if let Packet::TranslatedData(td) = &packet {
            // temporary special greppable logging for Param packets as I try to
            // work out what they do :)
            if td.tcp_function() == TcpFunction::ReadParam
                || td.tcp_function() == TcpFunction::WriteParam
            {
                warn!("got a Param packet! {:?}", td);
            }

            // inputs_store handling. If we've received any ReadInput, update inputs_store
            // with the contents. If we got the third (of three) packets, send out the combined
            // MQTT message with all the data.
            if td.device_function == DeviceFunction::ReadInput {
                use lxp::packet::{ReadInput, ReadInputs};

                let entry = inputs_store
                    .entry(td.datalog)
                    .or_insert_with(ReadInputs::default);

                match td.read_input() {
                    Ok(ReadInput::ReadInputAll(r_all)) => {
                        // no need for MQTT here, done below
                        self.save_input_all(r_all).await?
                    }

                    Ok(ReadInput::ReadInput1(r1)) => entry.set_read_input_1(r1),
                    Ok(ReadInput::ReadInput2(r2)) => entry.set_read_input_2(r2),
                    Ok(ReadInput::ReadInput3(r3)) => {
                        let datalog = r3.datalog;

                        entry.set_read_input_3(r3);

                        if let Some(input) = entry.to_input_all() {
                            if self.config.mqtt().enabled() {
                                let message = mqtt::Message::for_input_all(&input, datalog)?;
                                let channel_data = mqtt::ChannelData::Message(message);
                                if self.channels.to_mqtt.send(channel_data).is_err() {
                                    bail!("send(to_mqtt) failed - channel closed?");
                                }
                            }

                            self.save_input_all(Box::new(input)).await?;
                        }
                    }
                    Err(x) => warn!("ignoring {:?}", x),
                }
            }
        }

        if self.config.mqtt().enabled() {
            // returns a Vec of messages to send. could be none;
            // not every packet produces an MQ message (eg, heartbeats),
            // and some produce >1 (multi-register ReadHold)
            match Self::packet_to_messages(packet, self.config.mqtt().publish_individual_input()) {
                Ok(messages) => {
                    for message in messages {
                        let message = mqtt::ChannelData::Message(message);
                        if self.channels.to_mqtt.send(message).is_err() {
                            bail!("send(to_mqtt) failed - channel closed?");
                        }
                    }
                }
                Err(e) => {
                    // log error but avoid exiting loop as then we stop handling
                    // incoming packets. need better error handling here maybe?
                    error!("{}", e);
                }
            }
        }

        Ok(())
    }

    // Unlike input registers, holding registers are not broadcast by inverters,
    // but they are interesting nevertheless. Publishing the holding registers
    // when we connect to an inverter makes it easy for configuration data to be
    // tracked, which is particularly useful in conjunction with HomeAssistant.
    async fn inverter_connected(&self, datalog: Serial) -> Result<()> {
        let inverter = match self.config.enabled_inverter_with_datalog(datalog) {
            Some(inverter) => inverter,
            None => bail!("Unknown inverter connected: {}", datalog),
        };

        if !inverter.publish_holdings_on_connect() {
            return Ok(());
        }

        info!("Reading holding registers for inverter {}", datalog);

        let mut holdings = Vec::new();

        // We can only read holding registers in blocks of 40. Provisionally,
        // there are 6 pages of 40 values.
        for register in (0_u16..240).step_by(40) {
            let result = commands::read_hold::ReadHold::new(
                self.channels.clone(),
                inverter.clone(),
                register,
                40,
            )
            .run_uncached()
            .await;

            match result {
                Ok(Packet::TranslatedData(td)) => holdings.push(td),
                Ok(packet) => warn!("unexpected reply to ReadHold: {:?}", packet),
                // not all models have all of the registers, so try the rest
                Err(e) if e.is::<lxp::inverter::Rejected>() => warn!("{}", e),
                // anything else is a communication problem, so don't keep pestering it
                Err(e) => {
                    error!("{}", e);
                    break;
                }
            }
        }

        // Also send any special interpretive topics which are derived from
        // the holding registers.
        use commands::time_register_ops::{Action, ReadTimeRegister};
        for num in 1..=3 {
            for action in [
                Action::AcCharge(num),
                Action::ChargePriority(num),
                Action::ForcedDischarge(num),
                Action::AcFirst(num),
            ] {
                ReadTimeRegister::new(self.channels.clone(), inverter.clone(), action)
                    .publish_from(&holdings)?;
            }
        }

        Ok(())
    }

    async fn save_input_all(&self, input: Box<lxp::packet::ReadInputAll>) -> Result<()> {
        if self.config.influx().enabled() {
            let channel_data = influx::ChannelData::InputData(serde_json::to_value(&input)?);
            if self.channels.to_influx.send(channel_data).is_err() {
                // not fatal, and shouldn't stop us trying the database
                error!("send(to_influx) failed - channel closed?");
            }
        }

        if self.config.have_enabled_database() {
            let channel_data = database::ChannelData::ReadInputAll(input);
            if self.channels.to_database.send(channel_data).is_err() {
                // not fatal; the database might not be connected yet
                error!("send(to_database) failed, no database connected - discarding data");
            }
        }

        Ok(())
    }

    fn packet_to_messages(
        packet: Packet,
        publish_individual_input: bool,
    ) -> Result<Vec<mqtt::Message>> {
        match packet {
            Packet::Heartbeat(_) => Ok(Vec::new()), // always no message
            Packet::TranslatedData(td) => match td.device_function {
                DeviceFunction::ReadHold => mqtt::Message::for_hold(td),
                DeviceFunction::ReadInput => mqtt::Message::for_input(td, publish_individual_input),
                DeviceFunction::WriteSingle => mqtt::Message::for_hold(td),
                DeviceFunction::WriteMulti => Ok(Vec::new()), // TODO, for_hold might just work
                DeviceFunction::ReadHoldError
                | DeviceFunction::ReadInputError
                | DeviceFunction::WriteSingleError
                | DeviceFunction::WriteMultiError => Ok(Vec::new()),
            },
            Packet::ReadParam(rp) => mqtt::Message::for_param(rp),
            Packet::WriteParam(_) => Ok(Vec::new()), // ignoring for now
        }
    }
}
