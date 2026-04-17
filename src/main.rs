use std::error::Error;
use std::fmt::Display;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::process::exit;

use minifb::{Key, Window, WindowOptions};

const ZOOM: usize = 16;
const BUF_WIDTH: usize = 64 * ZOOM;
const BUF_HEIGHT: usize = 32 * ZOOM;

const FRAME_TIME: f32 = 1.0 / 60.0;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut buffer: Vec<u32> = vec![0; BUF_WIDTH * BUF_HEIGHT];

    let mut window = Window::new(
        "Chip8 Emulator",
        BUF_WIDTH,
        BUF_HEIGHT,
        WindowOptions::default(),
    )?;

    let mut emu = Chip8::new();
    emu.load_fonts();

    let args: Vec<String> = std::env::args().collect();
    // let args: Vec<String> = vec![
    //     "bums".to_string(),
    //     "./roms/sine.ch8".to_string(),
    //     "20".to_string(),
    // ];
    if let Some(file) = args.get(1) {
        // Load binary into emulator memory.
        let path = Path::new(file);
        let mut file = File::open(&path)?;
        let mut buffer: Vec<u8> = Vec::new();
        file.read_to_end(&mut buffer)?;
        for i in 0..buffer.len() {
            emu.memory[0x200 + i] = buffer[i];
        }
        println!(
            "Loaded ROM from {} into memory at {:4X}",
            path.display(),
            0x200
        );
    } else {
        let bin_name = args[0].split('/').last().unwrap_or("chip8");
        println!("Usage: {} <romfile>", bin_name);
        exit(1);
    }

    let mut tickrate = 200;
    if let Some(rate) = args.get(2) {
        if let Ok(rate) = u32::from_str_radix(&rate.as_str(), 10) {
            tickrate = rate;
        }
    }

    let mut time = std::time::SystemTime::now();
    let mut delta_timer: f32 = 0f32;
    let mut delta_sound: f32 = 0f32;

    'main: loop {
        let nt = std::time::SystemTime::now();
        let dt = nt.duration_since(time);
        let dtf = dt?.as_secs_f32();

        if dtf < FRAME_TIME {
            window.update();
            emu.read_inputs(&window);
            continue 'main;
        }

        time = nt;

        delta_timer += dtf;
        delta_sound += dtf;

        while delta_timer >= FRAME_TIME {
            delta_timer -= FRAME_TIME;
            emu.timer = emu.timer.saturating_sub(1);
        }

        while delta_sound >= FRAME_TIME {
            delta_sound -= FRAME_TIME;
            emu.sound_timer = emu.sound_timer.saturating_sub(1);
        }

        if emu.state == RunState::Running {
            for _ in 0..tickrate {
                emu.step();
            }
        }

        for y in 0..emu.height {
            for x in 0..emu.width {
                let pixel = emu.vram[x + y * emu.width] as u32;
                let color = (pixel > 0) as u32 * u32::MAX;
                set_pixel(&mut buffer, x, y, BUF_WIDTH / emu.width, color)
            }
        }

        window.update_with_buffer(&buffer, BUF_WIDTH, BUF_HEIGHT)?;

        if window.is_key_pressed(Key::Backquote, minifb::KeyRepeat::No) {
            emu.dump();
        }

        if !window.is_open() || window.is_key_down(Key::Escape) {
            break 'main;
        }
    }

    Ok(())
}

struct Chip8 {
    state: RunState,
    memory: [u8; 4096],
    vram: [u8; 128 * 64],
    width: usize,
    height: usize,
    v: [u8; 16],
    i: u16,
    pc: u16,
    stack: Vec<u16>,
    timer: u16,
    sound_timer: u16,
    tick: u128,
    random: PRNG,
    keys: [bool; 16],
    pkeys: [bool; 16],
}

#[derive(Eq, PartialEq, Debug)]
enum RunState {
    Running,
    Stopped,
}

#[derive(Debug)]
struct ExecutionError<'e> {
    message: &'e str,
    pc: u16,
}

impl<'e> ExecutionError<'e> {
    fn new(emu: &Chip8, message: &'e str) -> Self {
        Self {
            message,
            pc: emu.pc,
        }
    }
}

impl<'e> Display for ExecutionError<'e> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl<'e> Error for ExecutionError<'e> {}

impl Chip8 {
    fn new() -> Self {
        Self {
            state: RunState::Running,
            memory: [0; 4096],
            vram: [0; 128 * 64],
            width: 64,
            height: 32,
            v: [0; 16],
            i: 0,
            pc: 0x200, // Programs start at 0x200
            stack: Vec::new(),
            timer: 0,
            sound_timer: 0,
            tick: 0,
            random: PRNG(0xdeadbeef),
            keys: [false; 16],
            pkeys: [false; 16],
        }
    }

    fn load_fonts(&mut self) {
        let font: [u8; 80] = [
            0xF0, 0x90, 0x90, 0x90, 0xF0, // 0
            0x20, 0x60, 0x20, 0x20, 0x70, // 1
            0xF0, 0x10, 0xF0, 0x80, 0xF0, // 2
            0xF0, 0x10, 0xF0, 0x10, 0xF0, // 3
            0x90, 0x90, 0xF0, 0x10, 0x10, // 4
            0xF0, 0x80, 0xF0, 0x10, 0xF0, // 5
            0xF0, 0x80, 0xF0, 0x90, 0xF0, // 6
            0xF0, 0x10, 0x20, 0x40, 0x40, // 7
            0xF0, 0x90, 0xF0, 0x90, 0xF0, // 8
            0xF0, 0x90, 0xF0, 0x10, 0xF0, // 9
            0xF0, 0x90, 0xF0, 0x90, 0x90, // A
            0xE0, 0x90, 0xE0, 0x90, 0xE0, // B
            0xF0, 0x80, 0x80, 0x80, 0xF0, // C
            0xE0, 0x90, 0x90, 0x90, 0xE0, // D
            0xF0, 0x80, 0xF0, 0x80, 0xF0, // E
            0xF0, 0x80, 0xF0, 0x80, 0x80, // F
        ];

        self.memory[0x50..0x50 + 80].copy_from_slice(&font);
    }

    fn read_inputs(&mut self, window: &Window) {
        self.keys.fill(false);
        if window.is_key_down(Key::X) {
            self.keys[0x0] = true;
        }
        if window.is_key_down(Key::Key1) {
            self.keys[0x1] = true;
        }
        if window.is_key_down(Key::Key2) {
            self.keys[0x2] = true;
        }
        if window.is_key_down(Key::Key3) {
            self.keys[0x3] = true;
        }
        if window.is_key_down(Key::Q) {
            self.keys[0x4] = true;
        }
        if window.is_key_down(Key::W) {
            self.keys[0x5] = true;
        }
        if window.is_key_down(Key::E) {
            self.keys[0x6] = true;
        }
        if window.is_key_down(Key::A) {
            self.keys[0x7] = true;
        }
        if window.is_key_down(Key::S) {
            self.keys[0x8] = true;
        }
        if window.is_key_down(Key::D) {
            self.keys[0x9] = true;
        }
        if window.is_key_down(Key::Z) {
            self.keys[0xA] = true;
        }
        if window.is_key_down(Key::C) {
            self.keys[0xB] = true;
        }
        if window.is_key_down(Key::Key4) {
            self.keys[0xC] = true;
        }
        if window.is_key_down(Key::R) {
            self.keys[0xD] = true;
        }
        if window.is_key_down(Key::F) {
            self.keys[0xE] = true;
        }
        if window.is_key_down(Key::V) {
            self.keys[0xF] = true;
        }
    }

    fn step(&mut self) {
        let addr = self.pc as usize;
        let op = squish(&self.memory[addr..=addr + 1]);
        let tick = self.tick;

        match self.exec_op(op) {
            Ok(()) => {}
            Err(e) => {
                println!(
                    "[{:06}] Execution error at address {:#06X} [{:#06X}]: {}",
                    tick, e.pc, op, e.message
                );
                self.state = RunState::Stopped
            }
        }

        self.pkeys.copy_from_slice(&self.keys);

        self.tick += 1;
    }

    fn exec_op(&mut self, opcode: u16) -> Result<(), Box<ExecutionError<'_>>> {
        let nibbles: [u8; 4] = [
            ((opcode & 0xF000) >> 12) as u8,
            ((opcode & 0x0F00) >> 8) as u8,
            ((opcode & 0x00F0) >> 4) as u8,
            (opcode & 0x000F) as u8,
        ];

        self.pc += 2;

        match nibbles {
            [0x0, 0x0, 0xE, 0x0] => {
                // Clear screen.
                for i in 0..self.vram.len() {
                    self.vram[i] = 0;
                }
            }
            [0x0, 0x0, 0xE, 0xE] => {
                // Return from subroutine
                match self.stack.pop() {
                    Some(n) => {
                        self.pc = n;
                    }
                    None => {
                        return Err(Box::new(ExecutionError::new(
                            &self,
                            "Attempted to return from a subroutine but stack was empty.",
                        )));
                    }
                }
            }
            [0x0, 0x0, 0xf, 0xf] => {
                self.width = 128;
                self.height = 64;
            } // hires
            [0x0, 0x0, 0xc, y] => {
                // Scroll display down by Y
                self.vram.copy_within(
                    0..self.width * self.height - self.width * y as usize,
                    y as usize * self.width,
                );
                self.vram[0..self.width * y as usize].fill(0);
            }
            [0x0, a @ ..] => {
                let _a = smush(&a);
                // Call machine code routine
                // ???
                // return Err(Box::new(ExecutionError::new(
                //     &self,
                //     "Unknown machine code instruction opcode.",
                // )));
            }
            [0x1, a @ ..] => {
                let a = smush(&a);
                // Jump to @a
                self.pc = a;
            }
            [0x2, a @ ..] => {
                let a = smush(&a);
                // Call subroutine at @a
                self.stack.push(self.pc);
                self.pc = a;
            }
            [0x3, x, n @ ..] => {
                let n = smush(&n) as u8;
                // Skip next instruction if VX == NN
                if self.v[x as usize] == n {
                    self.pc += 2;
                }
            }
            [0x4, x, n @ ..] => {
                let n = smush(&n) as u8;
                // Skip next instruction if VX != NN
                if self.v[x as usize] != n {
                    self.pc += 2;
                }
            }
            [0x5, x, y, 0] => {
                // Skip the next instruction if VX == VY
                if self.v[x as usize] == self.v[y as usize] {
                    self.pc += 2;
                }
            }
            [0x6, x, n @ ..] => {
                let n = smush(&n) as u8;
                // Set VX to NN
                self.v[x as usize] = n;
            }
            [0x7, x, n @ ..] => {
                let n = smush(&n) as u8;
                // Add NN to Vx, carry unchanged
                self.v[x as usize] = self.v[x as usize].wrapping_add(n);
            }
            [0x8, x, y, o] => {
                match o {
                    0x0 => {
                        // Assign, Vx = Vy
                        self.v[x as usize] = self.v[y as usize];
                    }
                    0x1 => {
                        // BitOp, Vx |= Vy
                        self.v[x as usize] |= self.v[y as usize];
                    }
                    0x2 => {
                        // BitOp, Vx &= Vy
                        self.v[x as usize] &= self.v[y as usize];
                    }
                    0x3 => {
                        // BitOp, Vx ^= Vy
                        self.v[x as usize] ^= self.v[y as usize];
                    }
                    0x4 => {
                        // Math, Vx += Vy, Vf = 1 when overflow, else 0
                        let (v, o) = self.v[x as usize].overflowing_add(self.v[y as usize]);
                        self.v[x as usize] = v;
                        self.v[0xf] = o as u8;
                    }
                    0x5 => {
                        // Math, Vx -= Vy, Vf = 0 when underflow, else 1
                        let (v, u) = self.v[x as usize].overflowing_sub(self.v[y as usize]);
                        self.v[x as usize] = v;
                        self.v[0xf] = 1 - u as u8;
                    }
                    0x6 => {
                        // BitOp, Vx >>= Vy, Vf = shifted bit
                        let v = self.v[x as usize];
                        self.v[0xf] = v & 0x1;
                        self.v[x as usize] = v.unbounded_shr(1 as u32);
                    }
                    0x7 => {
                        // Math, Vx = Vy - Vx, Vf = 0 when underflow, else 1
                        let vx = self.v[x as usize];
                        let vy = self.v[y as usize];
                        let (v, u) = vy.overflowing_sub(vx);
                        self.v[x as usize] = v;
                        self.v[0xf] = u as u8;
                    }
                    0xE => {
                        // BitOp, Vx <<= 1, Vf = shifted bit
                        let v = self.v[x as usize];
                        self.v[0xf] = v & 0x80;
                        self.v[x as usize] = v.unbounded_shl(1 as u32);
                    }
                    _ => return Err(Box::new(ExecutionError::new(&self, "Invalid math opcode."))),
                }
            }
            [0x9, x, y, 0] => {
                // Conditional skip
                // Skip the next instruction if Vx != Vy
                if self.v[x as usize] != self.v[y as usize] {
                    self.pc += 2;
                }
            }
            [0xA, n @ ..] => {
                let n = smush(&n);
                // Set I = n
                self.i = n;
            }
            [0xB, n @ ..] => {
                let n = smush(&n);
                // Arithmetic jump
                // PC = V0 + n
                self.pc = (self.v[0] as u16).wrapping_add(n);
            }
            [0xC, x, n @ ..] => {
                let n = smush(&n);
                // Rand
                // Vx = rand() & n
                self.v[x as usize] = self.random.next() as u8 & n as u8;
            }
            [0xD, x, y, n] => {
                // Draw
                // draw(x, y, n)

                // Reset collision flag.
                self.v[0xf] = 0;

                let x = self.v[x as usize];
                let y = self.v[y as usize];

                // println!("Draw sprite {:04X} at {:04X}, {:04X}", self.i, x, y);

                // Loop over sprite pixels.
                for sy in 0..n {
                    for sx in 0..8 {
                        let mask = 0x1 << (7 - sx);

                        let sprite_byte = self.memory[self.i as usize + sy as usize];
                        let sprite_bit = sprite_byte & mask > 0;

                        let px = x.wrapping_add(sx) & (self.width as u8 - 1);
                        let py = y.wrapping_add(sy) & (self.height as u8 - 1);

                        let current_pixel = self.vram[px as usize + py as usize * self.width] > 0;
                        let new_pixel = current_pixel ^ sprite_bit;

                        if !new_pixel && current_pixel {
                            self.v[0xf] = 1;
                        }

                        self.vram[px as usize + py as usize * self.width] =
                            new_pixel as u8 * u8::MAX;
                    }
                }
            }
            [0xE, x, n @ ..] => {
                let n = smush(&n);
                match n {
                    0x9E => {
                        // KeyOp
                        // Skip the next instruction if key is down.
                        // if (key() == Vx)
                        if self.keys[self.v[x as usize] as usize] {
                            self.pc += 2;
                        }
                    }
                    0xA1 => {
                        // KeyOp
                        // Skip the next instruction if key is not down.
                        // if (key() != Vx)
                        // todo!()
                        if !self.keys[self.v[x as usize] as usize] {
                            self.pc += 2;
                        }
                    }
                    _ => {
                        return Err(Box::new(ExecutionError::new(
                            &self,
                            "Invalid KeyOp opcode.",
                        )));
                    }
                }
            }
            [0xF, x, n @ ..] => {
                let n = smush(&n);
                match n {
                    0x07 => {
                        // Timer
                        // Set Vx to the value of the delay timer.
                        // Vx = get_delay()
                        self.v[x as usize] = self.timer as u8;
                    }
                    0x0A => {
                        // KeyOp
                        // Block until key press, then store in Vx
                        // Vx = get_key()aaa
                        let mut newkey = false;
                        for i in 0..16 {
                            if self.keys[i] && !self.pkeys[i] {
                                newkey = true;
                                self.v[x as usize] = i as u8;
                                break;
                            }
                        }
                        if !newkey {
                            self.pc = self.pc.saturating_sub(2);
                        }
                    }
                    0x15 => {
                        // Timer
                        // Set delay timer to Vx
                        self.timer = self.v[x as usize] as u16;
                    }
                    0x18 => {
                        // Sound
                        // Set the sound timer to Vx
                        self.sound_timer = self.v[x as usize] as u16;
                    }
                    0x1E => {
                        // Memory
                        // Add Vx to I, Vf unaffected
                        self.i += self.v[x as usize] as u16;
                    }
                    0x29 => {
                        // Memory
                        // Set I to the location of the sprite for the character in Vx
                        // Only consider lowest nibble.
                        // Characters 0-F (in hex) are represented by a 4x5 font.
                        self.i = 0x50 + (self.v[x as usize] * 5) as u16;
                    }
                    0x33 => {
                        // BCD
                        // Store the BCD representation of Vx, with hundreds digits at memory location I, tens in location I+1, and ones in I+2
                        let ones = x % 10;
                        let tens = x % 100 - ones;
                        let hundreds = x - tens - ones;

                        self.memory[self.i as usize] = hundreds;
                        self.i += 1;
                        self.memory[self.i as usize] = tens;
                        self.i += 1;
                        self.memory[self.i as usize] = ones;
                        self.i += 1;
                    }
                    0x55 => {
                        // Memory
                        // Store from V0..=Vx, starting at address I. The offset from I is increased by 1 for each value, but I is left unchanged.
                        for i in 0..=x as usize {
                            self.memory[self.i as usize + i] = self.v[i];
                        }
                    }
                    0x65 => {
                        // Memory
                        // Load from memory into V0..=Vx, starting at address I. The offset from I is increased by 1 for each value read, but I is left unchanged.
                        for i in 0..=x as usize {
                            self.v[i] = self.memory[self.i as usize + i];
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn dump(&self) {
        // Dump the emulator state to the console.
        println!("Emulator state:");
        println!("----------------");
        println!("PC: {:04X}  I: {:04X}", self.pc, self.i);
        for r in 0..0x10 {
            print!("V{:X}: {:02X}", r, self.v[r]);
            if r % 4 == 3 {
                print!("\n");
            } else {
                print!("  ");
            }
        }
        println!("----------------");
        for i in 0..20 {
            let a = self.pc as usize + i - 8;
            let value = *self.memory.get(a).unwrap_or(&0u8);
            let is_pc = match self.pc == a as u16 {
                true => ">>",
                false => "  ",
            };
            print!("{}{:04X}: {:02X}", is_pc, a, value);
            if i % 4 == 3 {
                print!("\n");
            } else {
                print!("  ");
            }
        }
    }
}

fn set_pixel(buffer: &mut Vec<u32>, x: usize, y: usize, zoom: usize, state: u32) {
    let xx = x * zoom;
    let yy = y * zoom;
    for yi in yy..yy + zoom {
        let by = xx + yi * BUF_WIDTH;
        buffer[by..by + zoom].fill(state);
    }
}

// Smush nibbles into a u16
fn smush(n: &[u8]) -> u16 {
    n.iter().fold(0, |acc, &n| (acc << 4) | n as u16)
}

// Smush bytes into a u16
fn squish(b: &[u8]) -> u16 {
    b.iter().fold(0, |acc, &b| (acc << 8) | b as u16)
}

struct PRNG(u64);

impl PRNG {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

#[allow(dead_code)]
fn opcode_print(opcode: u16) -> String {
    let nibbles: [u8; 4] = [
        ((opcode & 0xF000) >> 12) as u8,
        ((opcode & 0x0F00) >> 8) as u8,
        ((opcode & 0x00F0) >> 4) as u8,
        (opcode & 0x000F) as u8,
    ];

    match nibbles {
        [0x0, 0x0, 0xE, 0x0] => {
            // Clear screen.
            "Clear screen".to_string()
        }
        [0x0, 0x0, 0xE, 0xE] => {
            // Return from subroutine
            "Return from subroutine".to_string()
        }
        [0x0, 0x0, 0xf, 0xf] => {
            // Switch to hires mode
            "Switch to hi-res".to_string()
        }
        [0x0, 0x0, 0xc, y] => {
            // Scroll display down by Y
            format!("Scroll Y by {:02x}", y)
        }
        [0x0, a @ ..] => {
            let a = smush(&a);
            format!("Unknown machine code call {:04x}", a)
        }
        [0x1, a @ ..] => {
            let a = smush(&a);
            // Jump to @a
            format!("Jump to {:04x}", a)
        }
        [0x2, a @ ..] => {
            let a = smush(&a);
            // Call subroutine at @a
            format!("Call subroutine @{:04x}", a)
        }
        [0x3, x, n @ ..] => {
            let n = smush(&n) as u8;
            // Skip next instruction if VX == NN
            format!("Skip if V{} == {:04x}", x, n)
        }
        [0x4, x, n @ ..] => {
            let n = smush(&n) as u8;
            // Skip next instruction if VX != NN
            format!("Skip if V{} != {:04x}", x, n)
        }
        [0x5, x, y, 0] => {
            // Skip the next instruction if VX == VY
            format!("Skip iv V{} == V{}", x, y)
        }
        [0x6, x, n @ ..] => {
            let n = smush(&n) as u8;
            // Set VX to NN
            format!("Set V{} to {:04x}", x, n)
        }
        [0x7, x, n @ ..] => {
            let n = smush(&n) as u8;
            // Add NN to Vx, carry unchanged
            format!("Add {:04x} to V{}, carry unchaned", n, x)
        }
        [0x8, x, y, o] => {
            match o {
                0x0 => {
                    // Assign, Vx = Vy
                    format!("V{} = V{}", x, y)
                }
                0x1 => {
                    // BitOp, Vx |= Vy
                    format!("V{} |= V{}", x, y)
                }
                0x2 => {
                    // BitOp, Vx &= Vy
                    format!("V{} &= V{}", x, y)
                }
                0x3 => {
                    // BitOp, Vx ^= Vy
                    format!("V{} ^= V{}", x, y)
                }
                0x4 => {
                    // Math, Vx += Vy, Vf = 1 when overflow, else 0
                    format!("V{} += V{}, Vf = overflow", x, y)
                }
                0x5 => {
                    // Math, Vx -= Vy, Vf = 0 when underflow, else 1
                    format!("V{} -= V{}, Vf = !borrow", x, y)
                }
                0x6 => {
                    // BitOp, Vx >>= 1, Vf = shifted bit
                    format!("V{} >>= 1, Vf = shifted bit", x)
                }
                0x7 => {
                    // Math, Vx = Vy - Vx, Vf = 0 when underflow, else 1
                    format!("V{} = V{} - V{}, Vf = !borrow", x, y, x)
                }
                0xE => {
                    // BitOp, Vx <<= 1, Vf = shifted bit
                    format!("V{} <<= V{}", x, y)
                }
                _ => format!("Invalid math op. {:04X}", opcode),
            }
        }
        [0x9, x, y, 0] => {
            // Conditional skip
            // Skip the next instruction if Vx != Vy
            format!("Skip next instruction if V{} = V{}", x, y)
        }
        [0xA, n @ ..] => {
            // I = n
            let n = squish(&n);
            format!("I = {:04x}", n)
        }
        [0xB, n @ ..] => {
            // Jump to n
            let n = squish(&n);
            format!("Jump to {:04x}", n)
        }
        [0xC, x, n @ ..] => {
            // Vx = Rand() & n
            let n = squish(&n);
            format!("V{} = rand() & {}", x, n)
        }
        [0xD, x, y, n] => {
            // Draw
            // draw(x, y, n)
            format!("Draw sprite {} at [V{}, V{}]", n, x, y)
        }
        [0xE, x, n @ ..] => {
            let n = smush(&n);
            match n {
                0x9E => {
                    // KeyOp
                    // Skip the next instruction if key is down.
                    // if (key() == Vx)
                    format!("Skip instruction if Key V{}", x)
                }
                0xA1 => {
                    // KeyOp
                    // Skip the next instruction if key is not down.
                    // if (key() != Vx)
                    // todo!()
                    format!("Skip instruction if Key != V{}", x)
                }
                _ => {
                    format!("Unknown instruction {:04x}", opcode)
                }
            }
        }
        [0xF, x, n @ ..] => {
            let n = smush(&n);
            match n {
                0x07 => {
                    // Timer
                    // Set Vx to the value of the delay timer.
                    // Vx = get_delay()
                    format!("Set timer to V{}", x)
                }
                0x0A => {
                    // KeyOp
                    // Block until key press, then store in Vx
                    // Vx = get_key()
                    format!("Wait until key, V{} = key", x)
                }
                0x15 => {
                    // Timer
                    // Set delay timer to Vx
                    format!("Set delay timer to V{}", x)
                }
                0x18 => {
                    // Sound
                    // Set the sound timer to Vx
                    format!("Set timer to V{}", x)
                }
                0x1E => {
                    // Memory
                    // Add Vx to I, Vf unaffected
                    format!("Add V{} to I", x)
                }
                0x29 => {
                    // Memory
                    // Set I to the location of the sprite for the character in Vx
                    // Only consider lowest nibble.
                    // Characters 0-F (in hex) are represented by a 4x5 font.
                    format!("Set I to the location of sprite V{}", x)
                }
                0x33 => {
                    // BCD
                    // Store the BCD representation of Vx, with hundreds digits at memory location I, tens in location I+1, and ones in I+2
                    format!("Store BCD representation of V{} at I..=I+2", x)
                }
                0x55 => {
                    // Memory
                    // Store from V0..=Vx, starting at address I. The offset from I is increased by 1 for each value, but I is left unchanged.
                    format!("Store into memory at I.. from V0..=V{}", x)
                }
                0x65 => {
                    // Memory
                    // Load from memory into V0..=Vx, starting at address I. The offset from I is increased by 1 for each value read, but I is left unchanged.
                    format!("Load from memory at I.. into V0..=V{}", x)
                }
                _ => format!("Unknown opcode {:04x}", opcode),
            }
        }
        _ => format!("Unknown opcode {:04x}", opcode),
    }
}
