//! A stuck `powercfg` holds up neither a fan write nor the restore of the fans.

use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use alien_core::Readback;

use super::cpu_boost::set;
use super::*;

const DEADLINE: Duration = Duration::from_secs(5);
const BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";

#[test]
fn a_fan_write_passes_while_powercfg_is_stuck() -> TestResult {
    let rig = rig(|_| {});
    let permit = rig.in_manual_mode()?;
    let (entered, release) = rig.plans().block_next_write();

    thread::scope(|scope| -> TestResult {
        // Owned here, so that a failure below lets the stuck call go.
        let release = release;
        let setting = scope.spawn(|| set(&rig, &permit));
        entered.recv_timeout(DEADLINE)?;
        let (done, fans) = mpsc::channel();
        let (control, permit) = (&rig.control, &permit);
        scope.spawn(move || done.send(control.set_fan_boost(permit, &boosts([50, 50]))));

        let written = fans.recv_timeout(DEADLINE)?;
        release.send(())?;

        assert!(matches!(written, Ok(Readback::Confirmed(_))));
        let set = setting.join().map_err(|_| "the boost write panicked")?;
        assert!(matches!(set, Ok(Readback::Confirmed(_))));
        Ok(())
    })
}

#[test]
fn disable_restores_the_fans_first_and_the_boost_mode_after_the_stuck_write() -> TestResult {
    let rig = rig(|_| {});
    let permit = rig.in_manual_mode()?;
    let (entered, release) = rig.plans().block_next_write();

    thread::scope(|scope| -> TestResult {
        let release = release;
        let setting = scope.spawn(|| set(&rig, &permit));
        entered.recv_timeout(DEADLINE)?;
        let disabling = scope.spawn(|| rig.control.disable(true));

        let started = Instant::now();
        while rig.machine().mode != 0xa1 {
            assert!(started.elapsed() < DEADLINE, "manual mode was not left");
            thread::sleep(Duration::from_millis(1));
        }
        release.send(())?;

        let set = setting.join().map_err(|_| "the boost write panicked")?;
        assert!(matches!(set, Err(BackendError::ControlOff)));
        disabling.join().map_err(|_| "disabling panicked")??;
        assert_eq!(rig.values(BALANCED), [5, 2]);
        // The second value was not written: the permit was gone by then.
        let writes = &rig.plans().writes;
        assert!(!writes.iter().any(|write| write.starts_with("/setdc")));
        Ok(())
    })
}

#[test]
fn an_ended_session_leaves_the_boost_mode_to_one_enabled_meanwhile() -> TestResult {
    let rig = rig(|_| {});
    let (permit, _) = rig.control.enable(false)?;
    set(&rig, &permit)?;

    // The boost step of an earlier disable, running late.
    rig.control.finish_disable(Ok(DisableReport::default()))?;

    assert_eq!(rig.values(BALANCED), [2, 0]);
    rig.control.disable(true)?;
    assert_eq!(rig.values(BALANCED), [5, 2]);
    Ok(())
}
