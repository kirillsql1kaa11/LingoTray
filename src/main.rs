#![windows_subsystem = "windows"]
mod deck;
use deck::*;
use std::{
    cell::RefCell,
    mem::{size_of, zeroed},
    os::windows::ffi::OsStrExt,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{LibraryLoader::*, Registry::*},
    UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
};
fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
thread_local! {
 static DATA:RefCell<Deck>=RefCell::new(Deck::load(std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("LingoTray/progress.txt")));
}
fn state<T>(f: impl FnOnce(&mut Deck) -> T) -> T {
    DATA.with(|v| f(&mut v.borrow_mut()))
}
const TRAY: u32 = WM_APP + 1;
const OPEN: u32 = WM_APP + 2;
const NAME: &str = "LingoTray";
unsafe fn error(s: &str) {
    MessageBoxW(null_mut(), w(s).as_ptr(), w(NAME).as_ptr(), MB_ICONWARNING);
}
unsafe fn startup(set: Option<bool>) -> bool {
    let key = w(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let name = w(NAME);
    let Ok(path) = std::env::current_exe() else {
        return false;
    };
    let value: Vec<u16> = [34]
        .into_iter()
        .chain(path.as_os_str().encode_wide())
        .chain(w("\" --silent"))
        .collect();
    let mut h = null_mut();
    if RegOpenKeyExW(
        HKEY_CURRENT_USER,
        key.as_ptr(),
        0,
        if set.is_some() {
            KEY_SET_VALUE
        } else {
            KEY_QUERY_VALUE
        },
        &mut h,
    ) != 0
    {
        return false;
    }
    let mut len = value.len() as u32 * 2;
    let ok = match set {
        Some(true) => RegSetValueExW(h, name.as_ptr(), 0, REG_SZ, value.as_ptr().cast(), len) == 0,
        Some(false) => RegDeleteValueW(h, name.as_ptr()) == 0,
        None => {
            let mut buf = vec![0u16; value.len()];
            RegQueryValueExW(
                h,
                name.as_ptr(),
                null(),
                null_mut(),
                buf.as_mut_ptr().cast(),
                &mut len,
            ) == 0
                && buf == value
        }
    };
    RegCloseKey(h);
    ok
}
unsafe fn tray(h: HWND, action: u32) -> bool {
    let mut n: NOTIFYICONDATAW = zeroed();
    n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = h;
    n.uID = 1;
    n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    n.uCallbackMessage = TRAY;
    n.hIcon = LoadIconW(GetModuleHandleW(null()), 1usize as _);
    if n.hIcon.is_null() {
        n.hIcon = LoadIconW(null_mut(), IDI_INFORMATION)
    }
    let tip = w("LingoTray • Английский");
    n.szTip[..tip.len()].copy_from_slice(&tip);
    Shell_NotifyIconW(action, &n) != 0
}
unsafe fn timer(h: HWND) {
    KillTimer(h, 1);
    let n = state(|d| d.interval);
    if n != 0 {
        SetTimer(h, 1, n * 60000, None);
    }
}
unsafe fn hide(h: HWND) {
    KillTimer(h, 2);
    ShowWindow(h, SW_HIDE);
    timer(h)
}
unsafe fn show(h: HWND, auto: bool) {
    KillTimer(h, 1);
    KillTimer(h, 2);
    if IsWindowVisible(h) == 0 || state(|d| d.answer.is_some()) {
        state(|d| d.next(now()))
    }
    let mut area: RECT = zeroed();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0);
    let s = |x: i32| (x * GetDpiForWindow(h) as i32 + 48) / 96;
    SetWindowPos(
        h,
        HWND_TOPMOST,
        area.right - s(428),
        area.bottom - s(326),
        s(410),
        s(308),
        SWP_SHOWWINDOW | SWP_NOACTIVATE,
    );
    if auto {
        SetTimer(h, 2, 22000, None);
    } else {
        SetForegroundWindow(h);
    }
    InvalidateRect(h, null(), 0);
}

unsafe fn save() {
    if state(|d| d.save()).is_err() {
        error("Не удалось сохранить прогресс.")
    }
}
unsafe fn menu(h: HWND) {
    let m = CreatePopupMenu();
    let active = startup(None);
    AppendMenuW(m, 0, 1, w("Открыть карточку").as_ptr());
    AppendMenuW(m, MF_SEPARATOR, 0, null());
    for (n, title) in [
        (15, "Каждые 15 минут"),
        (30, "Каждые 30 минут"),
        (60, "Каждый час"),
        (120, "Каждые 2 часа"),
        (0, "Без напоминаний"),
    ] {
        AppendMenuW(
            m,
            if state(|d| d.interval) == n {
                MF_CHECKED
            } else {
                0
            },
            100 + n as usize,
            w(title).as_ptr(),
        );
    }
    AppendMenuW(m, MF_SEPARATOR, 0, null());
    AppendMenuW(
        m,
        if active { MF_CHECKED } else { 0 },
        2,
        w("Автозапуск при входе").as_ptr(),
    );
    AppendMenuW(m, 0, 3, w("Выход").as_ptr());
    let mut p: POINT = zeroed();
    GetCursorPos(&mut p);
    SetForegroundWindow(h);
    let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, h, null());
    DestroyMenu(m);
    PostMessageW(h, WM_NULL, 0, 0);
    match cmd {
        1 => show(h, false),
        2 => {
            if !startup(Some(!active)) {
                error("Не удалось изменить автозапуск.")
            }
        }
        3 => {
            DestroyWindow(h);
        }
        100..=220 => {
            state(|d| d.interval = cmd as u32 - 100);
            save();
            hide(h)
        }
        _ => {}
    }
}
const MINT: u32 = 0xb6e137;
const WHITE: u32 = 0xfaf8f5;
const DIM: u32 = 0xc6b4a1;
const BG: u32 = 0x291e15;
struct Canvas(HDC, i32);
impl Canvas {
    fn px(&self, n: i32) -> i32 {
        (n * self.1 + 48) / 96
    }
    unsafe fn rect(&self, x: i32, y: i32, r: i32, b: i32, color: u32) {
        let brush = CreateSolidBrush(color);
        let old = SelectObject(self.0, brush);
        RoundRect(
            self.0,
            self.px(x),
            self.px(y),
            self.px(r),
            self.px(b),
            self.px(16),
            self.px(16),
        );
        SelectObject(self.0, old);
        DeleteObject(brush);
    }
    unsafe fn label(&self, s: &str, x: i32, y: i32, width: i32, size: i32, color: u32, bold: bool) {
        let txt = w(s);
        let mut size = self.px(size);
        loop {
            let font = CreateFontW(
                -size,
                0,
                0,
                0,
                if bold { 600 } else { 400 },
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                w("Segoe UI").as_ptr(),
            );
            let old = SelectObject(self.0, font);
            let mut dim: SIZE = zeroed();
            GetTextExtentPoint32W(self.0, txt.as_ptr(), txt.len() as i32 - 1, &mut dim);
            let fits = dim.cx <= self.px(width) || size <= self.px(11);
            if fits {
                SetTextColor(self.0, color);
                TextOutW(
                    self.0,
                    self.px(x),
                    self.px(y) - dim.cy / 2,
                    txt.as_ptr(),
                    txt.len() as i32 - 1,
                );
            }
            SelectObject(self.0, old);
            DeleteObject(font);
            if fits {
                break;
            }
            size -= 1;
        }
    }
    unsafe fn draw(&self, d: &Deck) {
        let c = self;
        c.label("LINGOTRAY", 20, 24, 112, 14, MINT, true);
        let count = d.stats.iter().filter(|x| x.0 > 0).count();
        c.label(
            &format!("Верно  {count} / {}", d.cards.len()),
            225,
            24,
            120,
            13,
            DIM,
            false,
        );
        c.label("×", 374, 22, 22, 24, DIM, false);
        c.label(d.cards[d.index].0, 20, 69, 370, 26, WHITE, true);
        c.label(
            match d.answer {
                None => "Выбери перевод",
                Some(a) if d.picks[a] == d.index => "Верно!",
                _ => "Верный ответ выделен зелёным",
            },
            20,
            107,
            370,
            15,
            MINT,
            false,
        );
        for (n, &i) in d.picks.iter().enumerate() {
            let y = 128 + 45 * n as i32;
            let correct = d.answer.is_some() && i == d.index;
            let bad = !correct && d.answer == Some(n);
            let accent = if correct {
                MINT
            } else if bad {
                0x9494ff
            } else {
                DIM
            };
            c.rect(
                18,
                y,
                392,
                y + 39,
                if correct {
                    0x403f19
                } else if bad {
                    0x393053
                } else {
                    0x403023
                },
            );
            c.label(
                if correct {
                    "✓"
                } else if bad {
                    "×"
                } else {
                    ["1", "2", "3"][n]
                },
                32,
                y + 19,
                22,
                16,
                accent,
                true,
            );
            c.label(
                d.cards[i].1,
                60,
                y + 19,
                320,
                16,
                if correct || bad { accent } else { WHITE },
                false,
            );
        }
        c.label("Esc   Скрыть", 21, 283, 150, 14, DIM, false);
        c.label(
            if d.answer.is_some() {
                "Дальше   →"
            } else {
                "Пропустить   →"
            },
            269,
            283,
            124,
            15,
            MINT,
            true,
        );
    }
}
unsafe fn paint(h: HWND) {
    let mut ps = zeroed();
    let dc = BeginPaint(h, &mut ps);
    let mem = CreateCompatibleDC(dc);
    let mut r = zeroed();
    GetClientRect(h, &mut r);
    let bmp = CreateCompatibleBitmap(dc, r.right, r.bottom);
    let prev = SelectObject(mem, bmp);
    let bg = CreateSolidBrush(BG);
    FillRect(mem, &r, bg);
    DeleteObject(bg);
    SetBkMode(mem, TRANSPARENT as _);
    SelectObject(mem, GetStockObject(NULL_PEN));
    state(|d| {
        if d.index < d.cards.len() {
            Canvas(mem, GetDpiForWindow(h) as i32).draw(d)
        }
    });
    BitBlt(dc, 0, 0, r.right, r.bottom, mem, 0, 0, SRCCOPY);
    SelectObject(mem, prev);
    DeleteObject(bmp);
    DeleteDC(mem);
    EndPaint(h, &ps);
}
unsafe fn choose(h: HWND, n: usize) {
    KillTimer(h, 2);
    if n == 3 {
        state(|d| d.next(now()))
    } else if state(|d| d.answer.is_none()) {
        state(|d| d.grade(n, now()));
        save();
        SetTimer(h, 2, 5500, None);
    } else {
        SetTimer(h, 2, 5500, None);
    }
    InvalidateRect(h, null(), 0);
}
unsafe extern "system" fn proc(h: HWND, msg: u32, a: usize, b: isize) -> isize {
    match msg {
        TRAY => match b as u32 {
            WM_LBUTTONUP => show(h, false),
            WM_RBUTTONUP => menu(h),
            _ => {}
        },
        OPEN => show(h, false),
        WM_TIMER if a == 1 => {
            let mut status = 0;
            if SHQueryUserNotificationState(&mut status) == 0
                && status == QUNS_ACCEPTS_NOTIFICATIONS
                && IsWindowVisible(h) == 0
                && state(|d| d.stats.iter().any(|s| s.1 <= now()))
            {
                show(h, true)
            }
        }
        WM_TIMER if a == 2 => hide(h),
        WM_LBUTTONUP => {
            let dpi = GetDpiForWindow(h) as i32;
            let x = (b as i16 as i32) * 96 / dpi;
            let y = ((b >> 16) as i16 as i32) * 96 / dpi;
            if (x >= 355 && y < 45) || (y >= 263 && x < 150) {
                hide(h)
            } else if y >= 263 && x >= 245 {
                choose(h, 3)
            } else if (18..392).contains(&x) && (128..263).contains(&y) && (y - 128) % 45 < 39 {
                choose(h, ((y - 128) / 45) as usize)
            }
        }
        WM_KEYDOWN if b & (1 << 30) == 0 => match a {
            27 => hide(h),
            49..=51 => choose(h, a - 49),
            97..=99 => choose(h, a - 97),
            13 | 32 | 39 => choose(h, 3),
            _ => {}
        },
        WM_PAINT => paint(h),
        WM_CLOSE => hide(h),
        WM_DESTROY => {
            tray(h, NIM_DELETE);
            PostQuitMessage(0);
        }
        _ if msg >= 0xc000 && msg == RegisterWindowMessageW(w("TaskbarCreated").as_ptr()) => {
            tray(h, NIM_ADD);
        }
        _ => return DefWindowProcW(h, msg, a, b),
    }
    0
}
fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        let class = w("LingoTrayRustV1");
        let existing = FindWindowW(class.as_ptr(), null());
        if !existing.is_null() {
            PostMessageW(existing, OPEN, 0, 0);
            return;
        }
        let mut wc: WNDCLASSW = zeroed();
        wc.lpfnWndProc = Some(proc);
        wc.hInstance = GetModuleHandleW(null());
        wc.lpszClassName = class.as_ptr();
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.style = CS_DROPSHADOW;
        RegisterClassW(&wc);
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.as_ptr(),
            w(NAME).as_ptr(),
            WS_POPUP,
            0,
            0,
            410,
            308,
            null_mut(),
            null_mut(),
            wc.hInstance,
            null(),
        );
        if h.is_null() || !tray(h, NIM_ADD) {
            error("Не удалось добавить LingoTray в область уведомлений.");
            return;
        }
        if std::env::args_os().any(|a| a == "--silent") {
            timer(h)
        } else {
            show(h, false)
        }
        let mut msg = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
