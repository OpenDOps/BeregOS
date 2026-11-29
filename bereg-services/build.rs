//! Compile the three board files into one table type.

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let docs = manifest.join("../docs/step5");
    let host = docs.join("host.board.toml");
    let h723 = docs.join("stm32h723.board.toml");
    let esp32 = docs.join("esp32.board.toml");
    for path in [&host, &h723, &esp32] {
        println!("cargo:rerun-if-changed={}", path.display());
    }

    let mut out = String::new();
    out.push_str("// Generated from docs/step5/*.board.toml. Do not edit.\n\n");
    emit(&mut out, "HOST", &fs::read_to_string(&host).unwrap());
    emit(&mut out, "H723", &fs::read_to_string(&h723).unwrap());
    emit(&mut out, "ESP32", &fs::read_to_string(&esp32).unwrap());

    let dest = PathBuf::from(env::var("OUT_DIR").unwrap()).join("boards.rs");
    fs::write(dest, out).unwrap();
}

fn emit(out: &mut String, name: &str, text: &str) {
    let board = parse(text);
    let name_rs = opt_str(board.name.as_deref());
    let mcu_rs = opt_str(board.mcu.as_deref());
    let bytes_rs = opt_u32(board.flash.bytes);
    let boot_rs = opt_str(board.flash.boot.as_deref());
    let qspi_rs = opt_bool(board.flash.qspi);
    out.push_str(&format!(
        "pub static {name}: Board = Board::new(\n    {name_rs},\n    {mcu_rs},\n    {ram},\n    {grant},\n    Flash {{\n        device: \"{device}\",\n        erase_bytes: {erase},\n        layout: {layout},\n        bytes: {bytes_rs},\n        boot: {boot_rs},\n        qspi: {qspi_rs},\n    }},\n    &[\n",
        ram = board.ram_bytes,
        grant = board.grant_cap,
        device = board.flash.device,
        erase = board.flash.erase_bytes,
        layout = board.flash.layout,
    ));
    for timer in &board.timers {
        let periods = timer
            .periods
            .iter()
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        out.push_str(&format!(
            "        Timer::new(\"{id}\", &[{periods}]),\n",
            id = timer.id,
        ));
    }
    out.push_str("    ],\n    &[\n");
    for pin in &board.pins {
        out.push_str(&format!(
            "        Pin::new(\n            \"{id}\",\n            &[{modes}],\n            {timer},\n            {idle},\n            {pad},\n            {header},\n            {af},\n            {channel},\n            {speed},\n            {function},\n            &[{mics}],\n            {role},\n            {clock},\n            {input},\n            {window_us},\n        ),\n",
            id = pin.id,
            modes = pin.modes.join(", "),
            timer = opt_str(pin.timer.as_deref()),
            idle = pin.idle,
            pad = opt_str(pin.pad.as_deref()),
            header = opt_str(pin.header.as_deref()),
            af = opt_u32(pin.af),
            channel = opt_u32(pin.channel),
            speed = opt_str(pin.speed.as_deref()),
            function = opt_str(pin.function.as_deref()),
            mics = pin
                .mics
                .iter()
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join(", "),
            role = pin.role,
            clock = opt_str(pin.clock.as_deref()),
            input = pin.input,
            window_us = opt_u32(pin.window_us),
        ));
    }
    out.push_str("    ],\n);\n\n");
}

fn opt_str(value: Option<&str>) -> String {
    match value {
        Some(text) => format!("Some(\"{text}\")"),
        None => "None".to_string(),
    }
}

fn opt_u32(value: Option<u32>) -> String {
    match value {
        Some(n) => format!("Some({n})"),
        None => "None".to_string(),
    }
}

fn opt_bool(value: Option<bool>) -> String {
    match value {
        Some(bit) => format!("Some({bit})"),
        None => "None".to_string(),
    }
}

struct BoardRaw {
    name: Option<String>,
    mcu: Option<String>,
    ram_bytes: u32,
    grant_cap: u32,
    flash: FlashRaw,
    timers: Vec<TimerRaw>,
    pins: Vec<PinRaw>,
}

struct TimerRaw {
    id: String,
    periods: Vec<u32>,
}

struct FlashRaw {
    device: String,
    erase_bytes: u32,
    layout: String,
    bytes: Option<u32>,
    boot: Option<String>,
    qspi: Option<bool>,
}

struct PinRaw {
    id: String,
    modes: Vec<String>,
    timer: Option<String>,
    idle: String,
    pad: Option<String>,
    header: Option<String>,
    af: Option<u32>,
    channel: Option<u32>,
    speed: Option<String>,
    function: Option<String>,
    mics: Vec<u32>,
    role: String,
    clock: Option<String>,
    input: String,
    window_us: Option<u32>,
}

enum Place {
    Root,
    Flash,
    Console,
    Timer(usize),
    Pin(usize),
}

fn parse(text: &str) -> BoardRaw {
    let mut name = None;
    let mut mcu = None;
    let mut ram_bytes = None;
    let mut grant_cap = None;
    let mut device = None;
    let mut erase_bytes = None;
    let mut layout = None;
    let mut bytes = None;
    let mut boot = None;
    let mut qspi = None;
    let mut timers: Vec<TimerRaw> = Vec::new();
    let mut pins: Vec<PinRaw> = Vec::new();
    let mut place = Place::Root;

    for (number, raw) in text.lines().enumerate() {
        let line = strip_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        let line_no = number + 1;
        if let Some(section) = line.strip_prefix("[[").and_then(|rest| rest.strip_suffix("]]")) {
            match section {
                "timer" => {
                    timers.push(TimerRaw {
                        id: String::new(),
                        periods: Vec::new(),
                    });
                    place = Place::Timer(timers.len() - 1);
                }
                "pin" => {
                    pins.push(PinRaw {
                        id: String::new(),
                        modes: Vec::new(),
                        timer: None,
                        idle: "None".to_string(),
                        pad: None,
                        header: None,
                        af: None,
                        channel: None,
                        speed: None,
                        function: None,
                        mics: Vec::new(),
                        role: "None".to_string(),
                        clock: None,
                        input: "None".to_string(),
                        window_us: None,
                    });
                    place = Place::Pin(pins.len() - 1);
                }
                other => panic!("line {line_no}: unknown table [[{other}]]"),
            }
            continue;
        }
        if let Some(section) = line.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
            place = match section {
                "flash" => Place::Flash,
                "console" => Place::Console,
                other => panic!("line {line_no}: unknown section [{other}]"),
            };
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .unwrap_or_else(|| panic!("line {line_no}: expected key = value"));
        let key = key.trim();
        let value = parse_value(value.trim(), line_no);
        match &mut place {
            Place::Root => match key {
                "name" => name = Some(value.string(line_no)),
                "mcu" => mcu = Some(value.string(line_no)),
                "ram_bytes" => ram_bytes = Some(value.int(line_no)),
                "grant_cap" => grant_cap = Some(value.int(line_no)),
                other => panic!("line {line_no}: unknown key {other}"),
            },
            Place::Flash => match key {
                "device" => device = Some(value.string(line_no)),
                "erase_bytes" => erase_bytes = Some(value.int(line_no)),
                "layout" => {
                    let text = value.string(line_no);
                    layout = Some(match text.as_str() {
                        "per-image" => "Layout::PerImage".to_string(),
                        "compact" => "Layout::Compact".to_string(),
                        other => panic!("line {line_no}: layout {other}"),
                    });
                }
                "bytes" => bytes = Some(value.int(line_no)),
                "boot" => boot = Some(value.string(line_no)),
                "qspi" => qspi = Some(value.bool(line_no)),
                other => panic!("line {line_no}: unknown flash key {other}"),
            },
            Place::Console => match key {
                "peripheral" | "tx" | "rx" => {}
                other => panic!("line {line_no}: unknown console key {other}"),
            },
            Place::Timer(index) => {
                let timer = &mut timers[*index];
                match key {
                    "id" => timer.id = value.string(line_no),
                    "periods_us" => timer.periods = value.ints(line_no),
                    other => panic!("line {line_no}: unknown timer key {other}"),
                }
            }
            Place::Pin(index) => {
                let pin = &mut pins[*index];
                match key {
                    "id" => pin.id = value.string(line_no),
                    "periods_us" => {
                        panic!("line {line_no}: periods_us belongs on the timer")
                    }
                    "modes" => {
                        pin.modes = value
                            .strings(line_no)
                            .into_iter()
                            .map(|mode| match mode.as_str() {
                                "pwm" => "Mode::Pwm".to_string(),
                                "gpio" => "Mode::Gpio".to_string(),
                                "pdm" => "Mode::Pdm".to_string(),
                                "reserved" => "Mode::Reserved".to_string(),
                                other => panic!("line {line_no}: mode {other}"),
                            })
                            .collect();
                    }
                    "timer" => pin.timer = Some(value.string(line_no)),
                    "idle" => {
                        let text = value.string(line_no);
                        pin.idle = match text.as_str() {
                            "low" => "Some(Idle::Low)".to_string(),
                            "high" => "Some(Idle::High)".to_string(),
                            "float" => "Some(Idle::Float)".to_string(),
                            other => panic!("line {line_no}: idle {other}"),
                        };
                    }
                    "pad" => pin.pad = Some(value.string(line_no)),
                    "header" => pin.header = Some(value.string(line_no)),
                    "af" => pin.af = Some(value.int(line_no)),
                    "channel" => pin.channel = Some(value.int(line_no)),
                    "speed" => pin.speed = Some(value.string(line_no)),
                    "function" => pin.function = Some(value.string(line_no)),
                    "mics" => pin.mics = value.ints(line_no),
                    "role" => {
                        let text = value.string(line_no);
                        pin.role = match text.as_str() {
                            "clock" => "Some(\"clock\")".to_string(),
                            other => panic!("line {line_no}: role {other}"),
                        };
                    }
                    "clock" => pin.clock = Some(value.string(line_no)),
                    "input" => {
                        let text = value.string(line_no);
                        pin.input = match text.as_str() {
                            "window" => "Some(\"window\")".to_string(),
                            other => panic!("line {line_no}: input {other}"),
                        };
                    }
                    "window_us" => pin.window_us = Some(value.int(line_no)),
                    other => panic!("line {line_no}: unknown pin key {other}"),
                }
            }
        }
    }

    for timer in &timers {
        if timer.id.is_empty() || timer.periods.is_empty() {
            panic!("a timer is missing id or periods_us");
        }
    }
    for pin in &pins {
        if pin.id.is_empty() || pin.modes.is_empty() {
            panic!("a pin is missing id or modes");
        }
    }

    BoardRaw {
        name,
        mcu,
        ram_bytes: ram_bytes.expect("ram_bytes"),
        grant_cap: grant_cap.expect("grant_cap"),
        flash: FlashRaw {
            device: device.expect("flash.device"),
            erase_bytes: erase_bytes.expect("erase_bytes"),
            layout: layout.expect("layout"),
            bytes,
            boot,
            qspi,
        },
        timers,
        pins,
    }
}

enum Value {
    Str(String),
    Int(u32),
    Bool(bool),
    Strs(Vec<String>),
    Ints(Vec<u32>),
}

impl Value {
    fn string(self, line: usize) -> String {
        match self {
            Value::Str(text) => text,
            _ => panic!("line {line}: expected a string"),
        }
    }

    fn int(self, line: usize) -> u32 {
        match self {
            Value::Int(n) => n,
            _ => panic!("line {line}: expected an integer"),
        }
    }

    fn bool(self, line: usize) -> bool {
        match self {
            Value::Bool(bit) => bit,
            _ => panic!("line {line}: expected a bool"),
        }
    }

    fn strings(self, line: usize) -> Vec<String> {
        match self {
            Value::Strs(items) => items,
            _ => panic!("line {line}: expected a list of strings"),
        }
    }

    fn ints(self, line: usize) -> Vec<u32> {
        match self {
            Value::Ints(items) => items,
            _ => panic!("line {line}: expected a list of integers"),
        }
    }
}

fn parse_value(raw: &str, line: usize) -> Value {
    if let Some(text) = raw.strip_prefix('"') {
        let text = text
            .strip_suffix('"')
            .unwrap_or_else(|| panic!("line {line}: unclosed string"));
        return Value::Str(text.to_string());
    }
    if raw == "true" {
        return Value::Bool(true);
    }
    if raw == "false" {
        return Value::Bool(false);
    }
    if let Some(inner) = raw.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
        let inner = inner.trim();
        if inner.is_empty() {
            return Value::Ints(Vec::new());
        }
        let parts: Vec<&str> = inner.split(',').map(|part| part.trim()).collect();
        if parts[0].starts_with('"') {
            return Value::Strs(
                parts
                    .into_iter()
                    .map(|part| parse_value(part, line).string(line))
                    .collect(),
            );
        }
        return Value::Ints(
            parts
                .into_iter()
                .map(|part| parse_value(part, line).int(line))
                .collect(),
        );
    }
    match raw.parse::<u32>() {
        Ok(n) => Value::Int(n),
        Err(_) => panic!("line {line}: bad value {raw}"),
    }
}

fn strip_comment(line: &str) -> &str {
    let mut in_string = false;
    for (index, byte) in line.bytes().enumerate() {
        if byte == b'"' {
            in_string = !in_string;
        }
        if byte == b'#' && !in_string {
            return &line[..index];
        }
    }
    line
}
