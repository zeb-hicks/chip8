#![feature(thread_sleep_until)]

use std::error::Error;
use std::fmt::Display;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::process::exit;

use minifb::{Key, Window, WindowOptions};

const ZOOM: usize = 16;
const WIDTH: usize = 64;
const HEIGHT: usize = 32;
const BUF_WIDTH: usize = WIDTH * ZOOM;
const BUF_HEIGHT: usize = HEIGHT * ZOOM;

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
        time = nt;

        let dtf = dt?.as_secs_f32();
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
            // emu.dump();
        }

        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let pixel = emu.vram[x + y * WIDTH] as u32;
                let color = (pixel > 0) as u32 * u32::MAX;
                set_pixel(&mut buffer, x, y, color)
            }
        }

        window.update_with_buffer(&buffer, BUF_WIDTH, BUF_HEIGHT)?;

        fn read_inputs(window: &Window) -> [bool; 16] {
            let keys = [
                window.is_key_down(Key::Key1),
                window.is_key_down(Key::Key2),
                window.is_key_down(Key::Key3),
                window.is_key_down(Key::Key4),
                window.is_key_down(Key::Q),
                window.is_key_down(Key::W),
                window.is_key_down(Key::E),
                window.is_key_down(Key::R),
                window.is_key_down(Key::A),
                window.is_key_down(Key::S),
                window.is_key_down(Key::D),
                window.is_key_down(Key::F),
                window.is_key_down(Key::Z),
                window.is_key_down(Key::X),
                window.is_key_down(Key::C),
                window.is_key_down(Key::V),
            ];
            keys
        }

        emu.keys = read_inputs(&window);

        if window.is_key_pressed(Key::Backquote, minifb::KeyRepeat::No) {
            emu.dump();
        }

        if !window.is_open() || window.is_key_down(Key::Escape) {
            break 'main;
        }

        // Delay for the rest of the sync period
        if let Some(next_tick) =
            std::time::Instant::now().checked_add(std::time::Duration::from_secs_f32(FRAME_TIME))
        {
            std::thread::sleep_until(next_tick);
        } else {
            return Err("Error attempting to sleep until the next frame.".into());
        }
    }

    Ok(())
}

struct Chip8 {
    state: RunState,
    memory: [u8; 4096],
    vram: [u8; 128 * 64],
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
        self.keys.fill(false);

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
            [0x0, 0x0, 0xf, 0xf] => {} // hires
            [0x0, 0x0, 0xc, y] => {
                // Scroll display down by Y
                self.vram
                    .copy_within(0..WIDTH * HEIGHT - WIDTH * y as usize, y as usize * WIDTH);
                self.vram[0..WIDTH * y as usize].fill(0);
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
                        self.v[x as usize] = v.unbounded_shr(self.v[y as usize] as u32);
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
                        self.v[x as usize] = v.unbounded_shl(self.v[y as usize] as u32);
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

                        let px = x.wrapping_add(sx) & 63;
                        let py = y.wrapping_add(sy) & 31;

                        let current_pixel = self.vram[px as usize + py as usize * WIDTH] > 0;
                        let new_pixel = current_pixel ^ sprite_bit;

                        if new_pixel && current_pixel {
                            self.v[0xf] = 1;
                        }

                        self.vram[px as usize + py as usize * WIDTH] = new_pixel as u8 * u8::MAX;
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
                        // Vx = get_key()
                        if self.keys == self.pkeys {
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
                        self.i = 0x50 + self.v[x as usize] as u16;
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

fn set_pixel(buffer: &mut Vec<u32>, x: usize, y: usize, state: u32) {
    let xx = x * ZOOM;
    let yy = y * ZOOM;
    for yi in yy..yy + ZOOM {
        for xi in xx..xx + ZOOM {
            buffer[xi + yi * BUF_WIDTH] = state;
        }
    }
}

fn smush(n: &[u8]) -> u16 {
    n.iter().fold(0, |acc, &n| (acc << 4) | n as u16)
}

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
