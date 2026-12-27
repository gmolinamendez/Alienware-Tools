//! How pages label fans and pick the sensors to show first. The vendor tool
//! prints the user's own sensor names, so a name is shown as it is and only
//! read to find the processor and the graphics card.

use crate::{FanReading, FanRole, TemperatureReading};

impl FanReading {
    /// "CPU fan 1", "GPU fan 3" or "Fan 5", numbered across all fans as the
    /// old app does, so two fans of one role never share a name.
    pub fn name(&self) -> String {
        let number = self.index + 1;
        match self.role {
            FanRole::Cpu => format!("CPU fan {number}"),
            FanRole::Gpu => format!("GPU fan {number}"),
            FanRole::Other => format!("Fan {number}"),
        }
    }
}

impl TemperatureReading {
    /// Degrees Celsius. 0 or less means the sensor was not read.
    pub fn degrees(&self) -> Option<f32> {
        self.temperature
            .map(|temperature| temperature.get())
            .filter(|&degrees| degrees > 0.0)
    }
}

/// The positions of the three sensors to show first: the processor, the
/// graphics card and the next one. A sensor that is not recognised only fills
/// a place left free, and keeps its own name. `None` where there are too few
/// sensors.
pub fn featured_sensors(sensors: &[TemperatureReading]) -> [Option<usize>; 3] {
    let words: Vec<Vec<String>> = sensors.iter().map(|sensor| words(&sensor.name)).collect();
    let find = |test: fn(&[String]) -> bool, taken: Option<usize>| {
        (0..words.len()).find(|&index| Some(index) != taken && test(&words[index]))
    };
    let mut cpu = find(|words| has(words, "CPU"), None);
    let mut gpu = find(|words| has(words, "GPU"), cpu);
    cpu = cpu.or_else(|| find(is_processor, gpu));
    gpu = gpu.or_else(|| find(is_graphics, cpu));

    let named = [cpu, gpu];
    let mut spare = (0..sensors.len()).filter(|&index| !named.contains(&Some(index)));
    cpu = cpu.or_else(|| spare.next());
    gpu = gpu.or_else(|| spare.next());
    [cpu, gpu, spare.next()]
}

fn words(name: &str) -> Vec<String> {
    name.split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_uppercase)
        .collect()
}

fn has(words: &[String], wanted: &str) -> bool {
    words.iter().any(|word| word == wanted)
}

/// Intel Core i3 to i9, Core Ultra and AMD Ryzen.
fn is_processor(words: &[String]) -> bool {
    ["I3", "I5", "I7", "I9", "RYZEN"]
        .iter()
        .any(|name| has(words, name))
        || words
            .windows(2)
            .any(|pair| pair[0] == "CORE" && pair[1] == "ULTRA")
}

/// GeForce RTX and GTX (also written together with the number), Radeon and Arc.
fn is_graphics(words: &[String]) -> bool {
    words.iter().any(|word| {
        word.starts_with("RTX") || word.starts_with("GTX") || word == "RADEON" || word == "ARC"
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Celsius;

    fn sensors(names: &[&str]) -> Vec<TemperatureReading> {
        names
            .iter()
            .map(|&name| TemperatureReading {
                name: name.to_owned(),
                temperature: Celsius::new(50.0).ok(),
            })
            .collect()
    }

    #[test]
    fn the_owners_sensor_names_are_recognised_in_any_order() {
        let list = sensors(&["ESIF sensor 0", "RTX 4090", "I9 13900HX", "ESIF sensor 1"]);
        assert_eq!(featured_sensors(&list), [Some(2), Some(1), Some(0)]);
    }

    #[test]
    fn the_words_cpu_and_gpu_come_before_product_names() {
        let list = sensors(&[
            "Ryzen 7 with Radeon Graphics",
            "GPU Internal Thermistor",
            "CPU Internal Thermistor",
        ]);
        assert_eq!(featured_sensors(&list), [Some(2), Some(1), Some(0)]);
    }

    #[test]
    fn unknown_sensors_fill_the_places_in_their_own_order() {
        let list = sensors(&["Arctic probe", "Core Ultra 9 185H", "SSD", "Board"]);
        assert_eq!(featured_sensors(&list), [Some(1), Some(0), Some(2)]);
        assert_eq!(featured_sensors(&sensors(&["SSD"])), [Some(0), None, None]);
    }

    #[test]
    fn zero_and_below_count_as_unread() {
        let mut reading = sensors(&["SSD"]).remove(0);
        assert_eq!(reading.degrees(), Some(50.0));
        for degrees in [0.0, -1.0] {
            reading.temperature = Celsius::new(degrees).ok();
            assert_eq!(reading.degrees(), None);
        }
    }

    #[test]
    fn two_fans_of_one_role_get_different_names() {
        let name = |index, role| {
            FanReading {
                index,
                role,
                rpm: None,
                max_rpm: None,
                boost: None,
                raw_boost: None,
            }
            .name()
        };
        assert_eq!(name(0, FanRole::Cpu), "CPU fan 1");
        assert_eq!(name(1, FanRole::Cpu), "CPU fan 2");
        assert_eq!(name(2, FanRole::Gpu), "GPU fan 3");
    }
}
