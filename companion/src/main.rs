//! tinySA companion: spectrum display, signal generator, radio, remote screen and console
//! for the tinySA and tinySA Ultra.

mod app;
mod audio;
mod settings;
mod tips;
mod protocol;
mod decode;
mod safety;
mod same;
mod sim;
mod measure;
mod wifi;
mod worker;

use std::process::ExitCode;

const USAGE: &str = "tinysa-companion [options]

  (no options)        open the window
  --demo              open the window connected to a simulated tinySA
  --port NAME         open the window and connect to this serial port
  --tab NAME          start on this tab: spectrum, generator, radio, screen, console or device
  --list              list the serial ports and exit
  --selftest [NAME]   without a window: connect (to the simulated device when no port is given),
                      sweep, fetch the screen to selftest-screen.png, play 3 seconds of the strongest
                      FM station through the speakers, and report
";

fn err(text: String) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::Other, text)
}

fn selftest(target: Option<String>) -> std::io::Result<()> {
    let mut d = worker::open(&target)?;
    println!("connected: {} ({}x{} screen, zero level {} dB)", d.version, d.width, d.height, d.zero_level);
    println!("battery: {}", d.command("vbat")?);
    d.command("rbw auto")?; // a task screen of the firmware may have left a narrow filter
    d.command("attenuate auto")?;
    let mut station = 98_100_000u64;
    for (start, stop, points) in [(87_500_000u64, 108_000_000u64, 290usize), (0, 800_000_000, 450)] {
        let t = std::time::Instant::now();
        let v = d.scan(start, stop, points)?;
        let (i, top) = v.iter().enumerate().fold((0, f32::MIN), |m, (i, &x)| if x > m.1 { (i, x) } else { m });
        let low = v.iter().cloned().fold(f32::MAX, f32::min);
        let f = start as f64 + (stop - start) as f64 / points as f64 * i as f64;
        println!("sweep {:.3}-{:.3} MHz: {} points in {:.2} s, strongest {:.1} dBm at {:.3} MHz, lowest {:.1} dBm",
                 start as f64 / 1e6, stop as f64 / 1e6, v.len(), t.elapsed().as_secs_f32(), top, f / 1e6, low);
        if stop == 108_000_000 {
            station = (f / 1e5).round() as u64 * 100_000;
        }
    }
    let t = std::time::Instant::now();
    let rgb = d.capture()?;
    image::save_buffer("selftest-screen.png", &rgb, d.width as u32, d.height as u32, image::ColorType::Rgb8)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
    println!("screen: {} bytes in {:.2} s, saved to selftest-screen.png", rgb.len(), t.elapsed().as_secs_f32());
    let (rbw, offset) = worker::RadioMode::Fm.tuning();
    match d.audio_start(station + offset, rbw) {
        Ok(()) => {
            let player = audio::Player::new();
            if let Err(e) = &player {
                println!("no sound output: {e}");
            }
            let mut demod = audio::Demod::new();
            demod.volume = 2.0;
            let (t, mut n, mut peak) = (std::time::Instant::now(), 0usize, 0f32);
            while t.elapsed() < std::time::Duration::from_secs(3) {
                let mut samples = Vec::new();
                d.audio_read(&mut samples)?;
                n += samples.len();
                let sound: Vec<f32> = samples.iter().map(|&s| demod.process(s)).collect();
                peak = sound.iter().fold(peak, |m, v| m.max(v.abs()));
                if let Ok(p) = &player {
                    p.push(&sound);
                }
            }
            let rate = n as f32 / t.elapsed().as_secs_f32();
            d.audio_stop()?;
            // retuning is stop and start again, as the window does for every step up or down
            for k in 1..=6u64 {
                let t = std::time::Instant::now();
                d.audio_start(station + offset + k * 100_000, rbw).map_err(|e| err(format!("retune {k}, start: {e}")))?;
                let started = t.elapsed();
                let mut samples = Vec::new();
                while t.elapsed() < started + std::time::Duration::from_millis(if k % 2 == 0 { 30 } else { 400 }) {
                    d.audio_read(&mut samples)?;
                }
                let t2 = std::time::Instant::now();
                d.audio_stop().map_err(|e| err(format!("retune {k}, stop: {e}")))?;
                println!("retune {k}: started in {:.0} ms, {} samples, stopped in {:.0} ms", started.as_secs_f32() * 1e3, samples.len(), t2.elapsed().as_secs_f32() * 1e3);
            }
            println!("radio {:.1} MHz FM: {n} samples, about {rate:.0} a second with what had queued up, loudest {peak:.2} of 1", station as f64 / 1e6);
        }
        Err(e) => println!("radio: {e}"),
    }
    println!("stations in the tinySA: {}", d.command("station")?.lines().count());
    println!("still in step after all that: version = {}", d.command("version")?.lines().next().unwrap_or(""));
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut connect: Option<Option<String>> = None;
    let mut tab = String::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--list" => {
                for p in worker::list_ports() {
                    println!("{p}");
                }
                return ExitCode::SUCCESS;
            }
            "--selftest" => {
                return match selftest(args.get(i + 1).cloned()) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(e) => {
                        eprintln!("self test failed: {e}");
                        ExitCode::FAILURE
                    }
                };
            }
            "--demo" => connect = Some(None),
            "--tab" if i + 1 < args.len() => {
                tab = args[i + 1].clone();
                i += 1;
            }
            "--port" if i + 1 < args.len() => {
                connect = Some(Some(args[i + 1].clone()));
                i += 1;
            }
            _ => {
                print!("{USAGE}");
                return if args[i] == "--help" || args[i] == "-h" { ExitCode::SUCCESS } else { ExitCode::FAILURE };
            }
        }
        i += 1;
    }
    match app::run(connect, &tab) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("cannot open the window: {e}");
            ExitCode::FAILURE
        }
    }
}
