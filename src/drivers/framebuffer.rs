//! Limine Linear Framebuffer console driver with embedded 8×8 bitmap font.
//!
//! Renders structured kernel boot messages directly onto the UEFI/BIOS graphical
//! framebuffer provided by Limine. Degrades safely to a no-op if no framebuffer
//! is available (e.g., headless QEMU).

use core::fmt;

use crate::sync::IrqSpinLock;

const FONT_W: usize = 8;
const LINE_H: usize = 10;
const MARGIN_X: usize = 12;
const MARGIN_Y: usize = 12;

const BG_COLOR: u32 = 0x0010_1726;
const FG_DEFAULT: u32 = 0x00E2_E8F0;

/// Minimal Limine framebuffer console state.
pub struct FramebufferConsole {
    addr: *mut u8,
    width: usize,
    height: usize,
    pitch: usize,
    bpp: usize,
    cursor_x: usize,
    cursor_y: usize,
    fg_color: u32,
    initialized: bool,
}

// SAFETY: Access to the raw framebuffer pointer is exclusively serialized by
// `FRAMEBUFFER`'s `IrqSpinLock`.
unsafe impl Send for FramebufferConsole {}

impl FramebufferConsole {
    pub const fn new_uninit() -> Self {
        Self {
            addr: core::ptr::null_mut(),
            width: 0,
            height: 0,
            pitch: 0,
            bpp: 0,
            cursor_x: MARGIN_X,
            cursor_y: MARGIN_Y,
            fg_color: FG_DEFAULT,
            initialized: false,
        }
    }

    /// Initializes the framebuffer console from Limine framebuffer metadata.
    ///
    /// # Safety
    /// `addr` must point to a valid Limine-mapped linear framebuffer of size
    /// `height * pitch` bytes with `bpp == 32`.
    pub unsafe fn init(
        &mut self,
        addr: *mut u8,
        width: usize,
        height: usize,
        pitch: usize,
        bpp: usize,
    ) {
        if addr.is_null() || bpp != 32 || width < 64 || height < 64 {
            return;
        }
        self.addr = addr;
        self.width = width;
        self.height = height;
        self.pitch = pitch;
        self.bpp = bpp;
        self.cursor_x = MARGIN_X;
        self.cursor_y = MARGIN_Y;
        self.fg_color = FG_DEFAULT;
        self.initialized = true;
        self.clear();
    }

    pub fn set_color(&mut self, rgb: u32) {
        self.fg_color = rgb;
    }

    pub fn clear(&mut self) {
        if !self.initialized {
            return;
        }
        for y in 0..self.height {
            let row = (self.addr as usize + y * self.pitch) as *mut u32;
            for x in 0..self.width {
                // SAFETY: `y < height` and `x < width` with `bpp == 32` inside Limine framebuffer.
                unsafe { row.add(x).write_volatile(BG_COLOR) };
            }
        }
        self.cursor_x = MARGIN_X;
        self.cursor_y = MARGIN_Y;
    }

    #[inline]
    fn put_pixel(&mut self, x: usize, y: usize, color: u32) {
        if x >= self.width || y >= self.height {
            return;
        }
        let offset = y * self.pitch + x * 4;
        // SAFETY: Bounds checked against `self.width` and `self.height` with `bpp == 32`.
        unsafe {
            let px = self.addr.add(offset) as *mut u32;
            px.write_volatile(color);
        }
    }

    fn newline(&mut self) {
        self.cursor_x = MARGIN_X;
        self.cursor_y += LINE_H;
        if self.cursor_y + LINE_H >= self.height.saturating_sub(MARGIN_Y) {
            self.clear();
        }
    }

    fn draw_char(&mut self, ch: u8) {
        if !self.initialized {
            return;
        }
        if ch == b'\n' {
            self.newline();
            return;
        }
        if ch == b'\r' {
            self.cursor_x = MARGIN_X;
            return;
        }
        if self.cursor_x + FONT_W >= self.width.saturating_sub(MARGIN_X) {
            self.newline();
        }
        let glyph = glyph_8x8(ch);
        for (row_idx, &bits) in glyph.iter().enumerate() {
            for col_idx in 0..FONT_W {
                let on = (bits & (0x80 >> col_idx)) != 0;
                let color = if on { self.fg_color } else { BG_COLOR };
                self.put_pixel(self.cursor_x + col_idx, self.cursor_y + row_idx, color);
            }
        }
        self.cursor_x += FONT_W;
    }

    pub fn write_str_raw(&mut self, s: &str) {
        if !self.initialized {
            return;
        }
        for b in s.bytes() {
            self.draw_char(b);
        }
    }
}

impl fmt::Write for FramebufferConsole {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.write_str_raw(s);
        Ok(())
    }
}

/// Global interrupt-safe framebuffer console.
pub static FRAMEBUFFER: IrqSpinLock<FramebufferConsole> =
    IrqSpinLock::new(FramebufferConsole::new_uninit());

/// Initializes the framebuffer console from a Limine framebuffer response.
pub fn init_from_limine(fb: &limine::framebuffer::Framebuffer<'_>) {
    // SAFETY: Limine guarantees the framebuffer address and geometry are valid
    // and identity/HHDM mapped for kernel access.
    unsafe {
        FRAMEBUFFER.lock().init(
            fb.addr(),
            fb.width() as usize,
            fb.height() as usize,
            fb.pitch() as usize,
            fb.bpp() as usize,
        );
    }
}

/// Writes formatted text to the framebuffer console with a specific RGB color.
pub fn write_fmt_colored(color: u32, args: fmt::Arguments<'_>) {
    use core::fmt::Write;
    let mut fb = FRAMEBUFFER.lock();
    if fb.initialized {
        fb.set_color(color);
        let _ = fb.write_fmt(args);
    }
}

/// Compact 8×8 uppercase/digit/symbol bitmap font for ASCII characters.
fn glyph_8x8(ch: u8) -> [u8; 8] {
    let c = if ch.is_ascii_lowercase() {
        ch.to_ascii_uppercase()
    } else {
        ch
    };
    match c {
        b' ' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
        b'0' => [0x3C, 0x66, 0x6E, 0x76, 0x66, 0x66, 0x3C, 0x00],
        b'1' => [0x18, 0x38, 0x18, 0x18, 0x18, 0x18, 0x7E, 0x00],
        b'2' => [0x3C, 0x66, 0x06, 0x1C, 0x30, 0x60, 0x7E, 0x00],
        b'3' => [0x3C, 0x66, 0x06, 0x1C, 0x06, 0x66, 0x3C, 0x00],
        b'4' => [0x0C, 0x1C, 0x3C, 0x6C, 0x7E, 0x0C, 0x0C, 0x00],
        b'5' => [0x7E, 0x60, 0x7C, 0x06, 0x06, 0x66, 0x3C, 0x00],
        b'6' => [0x3C, 0x60, 0x7C, 0x66, 0x66, 0x66, 0x3C, 0x00],
        b'7' => [0x7E, 0x06, 0x0C, 0x18, 0x30, 0x30, 0x30, 0x00],
        b'8' => [0x3C, 0x66, 0x66, 0x3C, 0x66, 0x66, 0x3C, 0x00],
        b'9' => [0x3C, 0x66, 0x66, 0x3E, 0x06, 0x0C, 0x38, 0x00],
        b'A' => [0x18, 0x3C, 0x66, 0x66, 0x7E, 0x66, 0x66, 0x00],
        b'B' => [0x7C, 0x66, 0x66, 0x7C, 0x66, 0x66, 0x7C, 0x00],
        b'C' => [0x3C, 0x66, 0x60, 0x60, 0x60, 0x66, 0x3C, 0x00],
        b'D' => [0x78, 0x6C, 0x66, 0x66, 0x66, 0x6C, 0x78, 0x00],
        b'E' => [0x7E, 0x60, 0x60, 0x7C, 0x60, 0x60, 0x7E, 0x00],
        b'F' => [0x7E, 0x60, 0x60, 0x7C, 0x60, 0x60, 0x60, 0x00],
        b'G' => [0x3C, 0x66, 0x60, 0x6E, 0x66, 0x66, 0x3E, 0x00],
        b'H' => [0x66, 0x66, 0x66, 0x7E, 0x66, 0x66, 0x66, 0x00],
        b'I' => [0x3C, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0x00],
        b'J' => [0x1E, 0x0C, 0x0C, 0x0C, 0x6C, 0x6C, 0x38, 0x00],
        b'K' => [0x66, 0x6C, 0x78, 0x70, 0x78, 0x6C, 0x66, 0x00],
        b'L' => [0x60, 0x60, 0x60, 0x60, 0x60, 0x60, 0x7E, 0x00],
        b'M' => [0x63, 0x77, 0x7F, 0x6B, 0x63, 0x63, 0x63, 0x00],
        b'N' => [0x66, 0x76, 0x7E, 0x7E, 0x6E, 0x66, 0x66, 0x00],
        b'O' => [0x3C, 0x66, 0x66, 0x66, 0x66, 0x66, 0x3C, 0x00],
        b'P' => [0x7C, 0x66, 0x66, 0x7C, 0x60, 0x60, 0x60, 0x00],
        b'Q' => [0x3C, 0x66, 0x66, 0x66, 0x6A, 0x6C, 0x36, 0x00],
        b'R' => [0x7C, 0x66, 0x66, 0x7C, 0x6C, 0x66, 0x66, 0x00],
        b'S' => [0x3C, 0x66, 0x60, 0x3C, 0x06, 0x66, 0x3C, 0x00],
        b'T' => [0x7E, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00],
        b'U' => [0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x3C, 0x00],
        b'V' => [0x66, 0x66, 0x66, 0x66, 0x66, 0x3C, 0x18, 0x00],
        b'W' => [0x63, 0x63, 0x63, 0x6B, 0x7F, 0x77, 0x63, 0x00],
        b'X' => [0x66, 0x66, 0x3C, 0x18, 0x3C, 0x66, 0x66, 0x00],
        b'Y' => [0x66, 0x66, 0x66, 0x3C, 0x18, 0x18, 0x18, 0x00],
        b'Z' => [0x7E, 0x06, 0x0C, 0x18, 0x30, 0x60, 0x7E, 0x00],
        b'-' => [0x00, 0x00, 0x00, 0x7E, 0x00, 0x00, 0x00, 0x00],
        b'_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7E, 0x00],
        b'=' => [0x00, 0x00, 0x7E, 0x00, 0x7E, 0x00, 0x00, 0x00],
        b':' => [0x00, 0x18, 0x18, 0x00, 0x18, 0x18, 0x00, 0x00],
        b'.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00],
        b',' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x30],
        b'|' => [0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00],
        b'[' => [0x3C, 0x30, 0x30, 0x30, 0x30, 0x30, 0x3C, 0x00],
        b']' => [0x3C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x3C, 0x00],
        b'(' => [0x0C, 0x18, 0x30, 0x30, 0x30, 0x18, 0x0C, 0x00],
        b')' => [0x30, 0x18, 0x0C, 0x0C, 0x0C, 0x18, 0x30, 0x00],
        b'/' => [0x06, 0x0C, 0x18, 0x30, 0x60, 0x40, 0x00, 0x00],
        b'+' => [0x00, 0x18, 0x18, 0x7E, 0x18, 0x18, 0x00, 0x00],
        b'>' => [0x30, 0x18, 0x0C, 0x06, 0x0C, 0x18, 0x30, 0x00],
        b'<' => [0x0C, 0x18, 0x30, 0x60, 0x30, 0x18, 0x0C, 0x00],
        b'!' => [0x18, 0x18, 0x18, 0x18, 0x18, 0x00, 0x18, 0x00],
        b'#' => [0x24, 0x24, 0x7E, 0x24, 0x7E, 0x24, 0x24, 0x00],
        b'@' => [0x3C, 0x66, 0x6E, 0x6A, 0x6E, 0x60, 0x3C, 0x00],
        b'%' => [0x62, 0x64, 0x08, 0x10, 0x26, 0x46, 0x00, 0x00],
        _ => [0x3C, 0x66, 0x0C, 0x18, 0x18, 0x00, 0x18, 0x00],
    }
}
