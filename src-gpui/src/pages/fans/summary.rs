//! The line above the four choices: how the computer is doing.

use alien_core::{SensorKind, featured_sensors};

use super::Data;

/// "CPU 54 °C · GPU 49 °C · Fans 2400 RPM".
pub(super) fn summary(data: &Data) -> String {
    let temperatures = &data.snapshot.temperatures;
    let mut parts: Vec<String> = featured_sensors(temperatures)
        .into_iter()
        .flatten()
        .filter_map(|featured| {
            let label = match featured.kind {
                SensorKind::Processor => "CPU",
                SensorKind::Graphics => "GPU",
                SensorKind::Other => return None,
            };
            let degrees = temperatures.get(featured.index)?.shown_degrees()?;
            Some(format!("{label} {degrees:.0} °C"))
        })
        .collect();
    let fans = data.snapshot.fans.iter();
    let fastest = fans.filter_map(|fan| fan.rpm.map(|rpm| rpm.get())).max();
    parts.extend(fastest.map(|rpm| format!("Fans up to {rpm} RPM")));
    parts.join("  ·  ")
}
