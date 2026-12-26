use cpal::{
    BufferSize, Device, Host, StreamConfig, SupportedBufferSize, SupportedStreamConfig,
    traits::{DeviceTrait, HostTrait},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Choice {
    pub name: String,
    ordinal: usize,
}

impl Choice {
    pub fn label(&self) -> String {
        if self.ordinal == 0 {
            self.name.clone()
        } else {
            format!("{} ({})", self.name, self.ordinal + 1)
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Options {
    pub input: Option<Choice>,
    pub output: Option<Choice>,
    pub buffer: Option<u32>,
}

#[derive(Default)]
pub(crate) struct Catalog {
    pub inputs: Vec<Choice>,
    pub outputs: Vec<Choice>,
}

impl Catalog {
    pub fn scan() -> Result<Self, String> {
        let host = cpal::default_host();
        Ok(Self {
            inputs: devices(&host, true)?
                .into_iter()
                .map(|(choice, _)| choice)
                .collect(),
            outputs: devices(&host, false)?
                .into_iter()
                .map(|(choice, _)| choice)
                .collect(),
        })
    }
}

pub(super) fn select(host: &Host, choice: Option<&Choice>, input: bool) -> Result<Device, String> {
    if let Some(choice) = choice {
        return devices(host, input)?
            .into_iter()
            .find(|(candidate, _)| candidate == choice)
            .map(|(_, device)| device)
            .ok_or_else(|| format!("El dispositivo «{}» no está disponible.", choice.label()));
    }
    if input {
        host.default_input_device()
    } else {
        host.default_output_device()
    }
    .ok_or_else(|| {
        format!(
            "El sistema no tiene un dispositivo de {} predeterminado.",
            if input { "entrada" } else { "salida" }
        )
    })
}

fn devices(host: &Host, input: bool) -> Result<Vec<(Choice, Device)>, String> {
    let mut names = std::collections::HashMap::new();
    let mut named = Vec::new();
    let mut add = |device: Device| {
        if let Ok(name) = device.name() {
            let ordinal = names.entry(name.clone()).or_insert(0);
            named.push((
                Choice {
                    name,
                    ordinal: *ordinal,
                },
                device,
            ));
            *ordinal += 1;
        }
    };
    if input {
        host.input_devices()
            .map_err(|err| format!("No se pudieron listar las entradas. {err}"))?
            .for_each(&mut add);
    } else {
        host.output_devices()
            .map_err(|err| format!("No se pudieron listar las salidas. {err}"))?
            .for_each(&mut add);
    }
    Ok(named)
}

pub(super) fn config(
    supported: &SupportedStreamConfig,
    buffer: Option<u32>,
    label: &str,
) -> Result<StreamConfig, String> {
    let mut config = supported.config();
    if let Some(buffer) = buffer {
        if let SupportedBufferSize::Range { min, max } = supported.buffer_size()
            && !(*min..=*max).contains(&buffer)
        {
            return Err(format!(
                "La {label} admite buffers de {min} a {max} muestras. Prueba otro tamaño o el modo automático."
            ));
        }
        config.buffer_size = BufferSize::Fixed(buffer);
    }
    Ok(config)
}
