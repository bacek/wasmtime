#![cfg(all(unix, not(miri)))]

use std::sync::mpsc;
use std::thread;
use std::time::Duration;
use wasmtime::*;

fn config() -> Config {
    let mut config = Config::new();
    config.signals_based_traps(true).interrupt_page(true);
    config
}

/// Whether the host compiles natively, as opposed to interpreting Pulley.
fn supported() -> bool {
    Engine::new(&config()).is_ok()
}

fn instantiate(wat: &str) -> Result<(Store<()>, Instance)> {
    let engine = Engine::new(&config())?;
    let module = Module::new(&engine, wat)?;
    let mut store = Store::new(&engine, ());
    let instance = Instance::new(&mut store, &module, &[])?;
    Ok((store, instance))
}

/// Interrupts `name` while it runs, and checks that the store works afterwards.
fn interrupt_while_running(wat: &str, name: &str) -> Result<()> {
    let (mut store, instance) = instantiate(wat)?;
    let run = instance.get_typed_func::<(), ()>(&mut store, name)?;
    let answer = instance.get_typed_func::<(), i32>(&mut store, "answer")?;
    let handle = store.interrupt_handle().unwrap();

    for _ in 0..20 {
        let interrupter = thread::spawn({
            let handle = handle.clone();
            move || {
                thread::sleep(Duration::from_millis(2));
                handle.interrupt()
            }
        });
        let trap = run.call(&mut store, ()).unwrap_err().downcast::<Trap>()?;
        assert_eq!(trap, Trap::Interrupt);
        interrupter.join().unwrap()?;

        handle.clear()?;
        assert_eq!(answer.call(&mut store, ())?, 42);
    }
    Ok(())
}

#[test]
#[cfg_attr(asan, ignore = "replaces the signal handler")]
fn running_wasm_is_interrupted() -> Result<()> {
    if !supported() {
        return Ok(());
    }
    let answer = r#"(func (export "answer") (result i32) i32.const 42)"#;

    // An empty loop, where nothing but the check keeps it from being endless.
    interrupt_while_running(
        &format!(r#"(module {answer} (func (export "run") (loop br 0)))"#),
        "run",
    )?;

    // Recursion without loops, only checked at function entry.
    let mut calls = String::new();
    for i in 0..64 {
        calls.push_str(&format!("(func $f{} (call $f{i}) (call $f{i}))", i + 1));
    }
    interrupt_while_running(
        &format!(r#"(module {answer} (func $f0) {calls} (export "run" (func $f64)))"#),
        "run",
    )?;

    // Nearly all the time is spent in the host, filling memory.
    interrupt_while_running(
        &format!(
            r#"(module {answer} (memory 64)
                (func (export "run")
                    (loop
                        (memory.fill (i32.const 0) (i32.const 1) (i32.const 0x400000))
                        br 0)))"#
        ),
        "run",
    )
}

#[test]
fn interrupt_is_sticky_until_cleared() -> Result<()> {
    if !supported() {
        return Ok(());
    }
    let (mut store, instance) = instantiate(r#"(module (func (export "f")))"#)?;
    let f = instance.get_typed_func::<(), ()>(&mut store, "f")?;
    let handle = store.interrupt_handle().unwrap();
    f.call(&mut store, ())?;

    handle.interrupt()?;
    handle.interrupt()?;
    for _ in 0..2 {
        let trap = f.call(&mut store, ()).unwrap_err().downcast::<Trap>()?;
        assert_eq!(trap, Trap::Interrupt);
    }

    handle.clear()?;
    handle.clear()?;
    f.call(&mut store, ())
}

#[test]
fn start_function_is_interrupted() -> Result<()> {
    if !supported() {
        return Ok(());
    }
    let engine = Engine::new(&config())?;
    let module = Module::new(&engine, "(module (func $f (loop br 0)) (start $f))")?;
    let mut store = Store::new(&engine, ());
    store.interrupt_handle().unwrap().interrupt()?;
    let trap = Instance::new(&mut store, &module, &[])
        .unwrap_err()
        .downcast::<Trap>()?;
    assert_eq!(trap, Trap::Interrupt);
    Ok(())
}

#[test]
fn only_one_store_is_interrupted() -> Result<()> {
    if !supported() {
        return Ok(());
    }
    let engine = Engine::new(&config())?;
    let module = Module::new(&engine, r#"(module (func (export "f")))"#)?;
    let mut interrupted = Store::new(&engine, ());
    let mut other = Store::new(&engine, ());
    interrupted.interrupt_handle().unwrap().interrupt()?;

    let instance = Instance::new(&mut interrupted, &module, &[])?;
    let f = instance.get_typed_func::<(), ()>(&mut interrupted, "f")?;
    assert!(f.call(&mut interrupted, ()).is_err());

    let instance = Instance::new(&mut other, &module, &[])?;
    let f = instance.get_typed_func::<(), ()>(&mut other, "f")?;
    f.call(&mut other, ())
}

#[test]
fn wasm_traps_after_interrupted_host_call_returns() -> Result<()> {
    if !supported() {
        return Ok(());
    }
    let engine = Engine::new(&config())?;
    let module = Module::new(
        &engine,
        r#"(module (import "" "" (func $host)) (func (export "f") (loop (call $host) (br 0))))"#,
    )?;
    let mut store = Store::new(&engine, ());
    let handle = store.interrupt_handle().unwrap();
    let host = Func::wrap(&mut store, move || handle.interrupt());
    let instance = Instance::new(&mut store, &module, &[host.into()])?;
    let f = instance.get_typed_func::<(), ()>(&mut store, "f")?;
    let trap = f.call(&mut store, ()).unwrap_err().downcast::<Trap>()?;
    assert_eq!(trap, Trap::Interrupt);
    Ok(())
}

#[test]
fn handle_outlives_store() -> Result<()> {
    if !supported() {
        return Ok(());
    }
    let engine = Engine::new(&config())?;
    let handle = Store::new(&engine, ()).interrupt_handle().unwrap();
    handle.interrupt()?;
    handle.clear()
}

/// A fault from any other cause must not be mistaken for an interrupt.
#[test]
fn other_faults_keep_their_trap_code() -> Result<()> {
    if !supported() {
        return Ok(());
    }
    let (mut store, instance) = instantiate(
        r#"(module (memory 1)
            (func (export "f") (param i32) (result i32) (i32.load (local.get 0))))"#,
    )?;
    let f = instance.get_typed_func::<i32, i32>(&mut store, "f")?;
    let trap = f.call(&mut store, -8).unwrap_err().downcast::<Trap>()?;
    assert_eq!(trap, Trap::MemoryOutOfBounds);
    Ok(())
}

/// Requests and withdraws interrupts while short calls come and go.
#[test]
fn concurrent_interrupts_and_calls() -> Result<()> {
    if !supported() {
        return Ok(());
    }
    let (mut store, instance) = instantiate(
        r#"(module (func (export "f") (param i32) (result i32)
            (i32.add (local.get 0) (i32.const 1))))"#,
    )?;
    let f = instance.get_typed_func::<i32, i32>(&mut store, "f")?;
    let handle = store.interrupt_handle().unwrap();
    let (stop, stopped) = mpsc::channel::<()>();
    let flipper = thread::spawn(move || -> Result<()> {
        while let Err(mpsc::TryRecvError::Empty) = stopped.try_recv() {
            handle.interrupt()?;
            handle.clear()?;
        }
        Ok(())
    });
    for i in 0..50_000 {
        match f.call(&mut store, i) {
            Ok(result) => assert_eq!(result, i + 1),
            Err(error) => assert_eq!(error.downcast::<Trap>()?, Trap::Interrupt),
        }
    }
    drop(stop);
    flipper.join().unwrap()
}

#[test]
fn invalid_configurations_are_rejected() {
    assert!(Engine::new(config().signals_based_traps(false)).is_err());
    assert!(Engine::new(config().epoch_interruption(true)).is_err());
    for target in ["pulley64", "riscv64gc-unknown-linux-gnu"] {
        let error = Engine::new(config().target(target).unwrap())
            .err()
            .expect("target without `interrupt_poll`");
        assert!(
            error.to_string().contains("only supported on"),
            "{target}: {error}"
        );
    }
}

#[test]
fn no_handle_unless_enabled() {
    let store = Store::new(&Engine::default(), ());
    assert!(store.interrupt_handle().is_none());
}
