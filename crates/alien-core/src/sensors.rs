//! How pages label fans and pick the sensors to show first. The vendor tool
//! prints the user's own sensor names, so a name is shown as it is and only
//! read to find the processor and the graphics card.

use crate::{FanReading, FanRole, Rpm, TemperatureReading};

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

    /// "2400 RPM · 46 % of listed speed", as far as the machine reported it.
    /// 0 is a real reading, so it is never "--". The percentage is speed
    /// against the maximum the BIOS lists, not boost. Fans can spin faster
    /// than that, so from 100 on it reads "Full speed" and no number.
    pub fn speed_text(&self) -> String {
        match (self.rpm.map(Rpm::get), self.percent_of_max()) {
            (Some(0), _) => "0 RPM · Not spinning".to_owned(),
            (Some(rpm), Some(100..)) => format!("{rpm} RPM · Full speed"),
            (Some(rpm), Some(percent)) => format!("{rpm} RPM · {percent} % of listed speed"),
            (Some(rpm), None) => format!("{rpm} RPM"),
            (None, _) => "--".to_owned(),
        }
    }
}

/// Above this no chip or board is still running, so a reading is nonsense.
const HIGHEST_PLAUSIBLE: f32 = 125.;

impl TemperatureReading {
    /// Degrees Celsius. 0 or less means the sensor was not read.
    pub fn degrees(&self) -> Option<f32> {
        self.temperature
            .map(|temperature| temperature.get())
            .filter(|&degrees| degrees > 0.0)
    }

    /// The reading as it may be shown: `None` if the sensor was not read or
    /// the value is nonsense. For display only; the fan loop takes
    /// [`Self::degrees`].
    pub fn shown_degrees(&self) -> Option<f32> {
        self.degrees().filter(|_| !self.is_nonsense())
    }

    /// Whether the sensor answers with a value no working machine has.
    pub fn is_nonsense(&self) -> bool {
        self.degrees()
            .is_some_and(|degrees| degrees > HIGHEST_PLAUSIBLE)
    }
}

/// What a featured sensor was recognised as. Anything that acts on the
/// processor or graphics temperature must check this, not the place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SensorKind {
    Processor,
    Graphics,
    /// Not recognised as either, or a further sensor.
    Other,
}

/// A sensor picked to be shown first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeaturedSensor {
    /// Position in the list of sensors.
    pub index: usize,
    pub kind: SensorKind,
}

/// The three sensors to show first: the processor, the graphics card and the
/// next one. A sensor that is not recognised only fills a place left free,
/// keeps its own name and is of kind `Other`. `None` where there are too few
/// sensors. A sensor with a nonsense reading is never picked.
pub fn featured_sensors(sensors: &[TemperatureReading]) -> [Option<FeaturedSensor>; 3] {
    let words: Vec<Vec<String>> = sensors.iter().map(|sensor| words(&sensor.name)).collect();
    let usable: Vec<usize> = (0..sensors.len())
        .filter(|&index| !sensors[index].is_nonsense())
        .collect();
    let find = |test: fn(&[String]) -> bool, taken: Option<usize>| {
        let mut others = usable.iter().filter(|&&index| Some(index) != taken);
        others.find(|&&index| test(&words[index])).copied()
    };
    let mut cpu = find(|words| has(words, "CPU"), None);
    let mut gpu = find(|words| has(words, "GPU"), cpu);
    cpu = cpu.or_else(|| find(is_processor, gpu));
    gpu = gpu.or_else(|| find(is_graphics, cpu));

    let named = [cpu, gpu];
    let mut spare = usable
        .iter()
        .copied()
        .filter(|&index| !named.contains(&Some(index)));
    let mut place = |found: Option<usize>, kind| match found {
        Some(index) => Some(FeaturedSensor { index, kind }),
        None => spare.next().map(|index| FeaturedSensor {
            index,
            kind: SensorKind::Other,
        }),
    };
    [
        place(cpu, SensorKind::Processor),
        place(gpu, SensorKind::Graphics),
        place(None, SensorKind::Other),
    ]
}

fn words(name: &str) -> Vec<String> {
    name.split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_uppercase)
        // Trade marks, as in "Core(TM) Ultra".
        .filter(|word| word != "TM" && word != "R")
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

    fn positions(sensors: &[TemperatureReading]) -> [Option<usize>; 3] {
        featured_sensors(sensors).map(|place| place.map(|place| place.index))
    }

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
    fn a_reading_above_125_is_not_shown_but_still_counts_as_read() {
        let mut list = sensors(&["SSD"]);
        list[0].temperature = Celsius::new(125.0).ok();
        assert_eq!(list[0].shown_degrees(), Some(125.0));

        list[0].temperature = Celsius::new(126.0).ok();
        assert_eq!(list[0].shown_degrees(), None);
        assert_eq!(list[0].degrees(), Some(126.0));
    }

    #[test]
    fn a_nonsense_sensor_is_never_featured_and_an_unread_one_keeps_its_place() {
        let mut list = sensors(&["CPU", "GPU", "Board", "SSD"]);
        list[0].temperature = Celsius::new(130.0).ok();
        list[2].temperature = Celsius::new(130.0).ok();
        list[1].temperature = None;

        assert_eq!(positions(&list), [Some(3), Some(1), None]);
    }

    #[test]
    fn the_owners_sensor_names_are_recognised_in_any_order() {
        let list = sensors(&["ESIF sensor 0", "RTX 4090", "I9 13900HX", "ESIF sensor 1"]);
        assert_eq!(positions(&list), [Some(2), Some(1), Some(0)]);
    }

    #[test]
    fn the_words_cpu_and_gpu_come_before_product_names() {
        let list = sensors(&[
            "Ryzen 7 with Radeon Graphics",
            "GPU Internal Thermistor",
            "CPU Internal Thermistor",
        ]);
        assert_eq!(positions(&list), [Some(2), Some(1), Some(0)]);
    }

    #[test]
    fn unknown_sensors_fill_the_places_in_their_own_order() {
        let list = sensors(&["Arctic probe", "Core Ultra 9 185H", "SSD", "Board"]);
        assert_eq!(positions(&list), [Some(1), Some(0), Some(2)]);
        assert_eq!(positions(&sensors(&["SSD"])), [Some(0), None, None]);
    }

    #[test]
    fn a_list_without_a_known_processor_or_graphics_says_so() {
        let places = featured_sensors(&sensors(&["SSD", "Board", "ESIF sensor 0"]));
        assert_eq!(
            places.map(|place| place.map(|place| place.kind)),
            [Some(SensorKind::Other); 3]
        );
        let places = featured_sensors(&sensors(&["SSD", "RTX 4090"]));
        assert_eq!(
            places.map(|place| place.map(|place| (place.index, place.kind))),
            [
                Some((0, SensorKind::Other)),
                Some((1, SensorKind::Graphics)),
                None
            ]
        );
    }

    #[test]
    fn trade_marks_do_not_hide_a_processor() {
        let list = sensors(&["SSD", "Intel(R) Core(TM) Ultra 9 185H"]);
        let first = featured_sensors(&list)[0];
        assert_eq!(
            first.map(|place| (place.index, place.kind)),
            Some((1, SensorKind::Processor))
        );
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
    fn a_fan_at_or_above_the_listed_speed_shows_no_percentage_over_100() {
        let text = |rpm| {
            FanReading {
                index: 0,
                role: FanRole::Cpu,
                rpm: Some(Rpm::new(rpm)),
                max_rpm: Some(Rpm::new(6400)),
                boost: None,
                raw_boost: None,
            }
            .speed_text()
        };
        assert_eq!(text(6336), "6336 RPM · 99 % of listed speed");
        assert_eq!(text(6400), "6400 RPM · Full speed");
        assert_eq!(text(8982), "8982 RPM · Full speed");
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
