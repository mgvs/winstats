//! The dialogs, drawn like the ones of Windows 11: a title, a text and one or two buttons on a
//! footer; `prompt` adds a line to type in (a remote machine's address, token or label), for the
//! label also a checkbox and a live preview of how the strip will look. The text box and the
//! buttons are ordinary controls under the drawing, so Enter, Esc, Tab and screen readers work;
//! the window opens just above the point it is given (the taskbar).

use std::cell::{Cell, RefCell};
use std::sync::Once;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, SetBkColor, SetTextColor,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, FF_DONTCARE, HBRUSH, HDC, HFONT, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, OUT_DEFAULT_PRECIS, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, EM_SETLIMITTEXT, EM_SETSEL, ODS_FOCUS, ODS_SELECTED};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::canvas::{Canvas, Color, FontSpec, FW_NORMAL, FW_SEMIBOLD};
use crate::icons::Icon;
use crate::popup::cards::on_color;
use crate::util::{pcwstr, wide};

const ID_EDIT: i32 = 100;
const ID_CHECK: i32 = 101;
const CLASS: &str = "WinStatsPrompt";
const PREVIEW_CLASS: &str = "WinStatsPromptPreview";

/// Draws the preview into a canvas of the given size for the text typed and the checkbox state;
/// `advance` (from the preview's timer) moves its sample data on by a step.
pub type PreviewFn = Box<dyn FnMut(&mut Canvas, i32, i32, &str, bool, bool)>;
/// how often the preview's data moves on
const PREVIEW_TICK_MS: u32 = 400;

/// What a prompt shows beyond the text box: a checkbox (its text and state) and a preview.
#[derive(Default)]
pub struct Extras {
    pub check: Option<(String, bool)>,
    pub preview: Option<PreviewFn>,
}

struct Preview {
    draw: PreviewFn,
    canvas: Canvas,
    hwnd: HWND,
}

/// Where a dialog opens and how it looks.
#[derive(Clone, Copy)]
pub struct Place {
    pub dpi: u32,
    /// the window sits just above this point, centred on it
    pub above: POINT,
    pub light: bool,
    pub accent: Color,
}

impl Place {
    fn s(&self, dip: f32) -> i32 {
        (dip * self.dpi as f32 / 96.0).round() as i32
    }

    fn text(&self) -> Color {
        if self.light { Color::rgb(0x1B, 0x1B, 0x1B) } else { Color::rgb(0xFF, 0xFF, 0xFF) }
    }

    /// The dialog's background: also what a preview is drawn on.
    pub fn back(&self) -> Color {
        if self.light { Color::rgb(0xFF, 0xFF, 0xFF) } else { Color::rgb(0x2B, 0x2C, 0x2F) }
    }

    fn footer(&self) -> Color {
        if self.light { Color::rgb(0xF1, 0xF4, 0xF8) } else { Color::rgb(0x20, 0x21, 0x23) }
    }

    fn field(&self) -> Color {
        if self.light { Color::rgb(0xFF, 0xFF, 0xFF) } else { Color::rgb(0x1F, 0x20, 0x22) }
    }

    fn line(&self) -> Color {
        self.text().alpha(if self.light { 0.15 } else { 0.18 })
    }
}

/// The open dialog as its window procedure needs it.
struct Open {
    place: Place,
    /// what is painted behind the controls
    canvas: Canvas,
    scratch: Canvas,
    field: HBRUSH,
    checked: bool,
    labels: Vec<(i32, String)>,
}

thread_local! {
    /// what the open dialog ended with: Some((text, checkbox)) on OK, None on Cancel / close
    static RESULT: RefCell<Option<(String, bool)>> = const { RefCell::new(None) };
    static PREVIEW: RefCell<Option<Preview>> = const { RefCell::new(None) };
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
    /// one dialog at a time: a second one would take the first one's state
    static BUSY: Cell<bool> = const { Cell::new(false) };
}

/// The text in the edit box and the checkbox state of the open prompt.
unsafe fn current(hwnd: HWND) -> (String, bool) {
    unsafe {
        let edit = GetDlgItem(hwnd, ID_EDIT).unwrap_or_default();
        let mut buf = [0u16; 300];
        let n = if edit.is_invalid() { 0 } else { GetWindowTextW(edit, &mut buf) as usize };
        let text = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
        (text, OPEN.with(|o| o.try_borrow().ok().and_then(|o| o.as_ref().map(|o| o.checked)).unwrap_or(false)))
    }
}

/// Draw the preview again for what the prompt holds now; `advance` moves its data on.
unsafe fn refresh_preview(hwnd: HWND, advance: bool) {
    let (text, checked) = unsafe { current(hwnd) };
    PREVIEW.with(|p| {
        if let Some(p) = p.borrow_mut().as_mut() {
            let mut r = RECT::default();
            unsafe {
                let _ = GetClientRect(p.hwnd, &mut r);
            }
            (p.draw)(&mut p.canvas, r.right - r.left, r.bottom - r.top, &text, checked, advance);
            unsafe {
                let _ = InvalidateRect(p.hwnd, None, false);
            }
        }
    });
}

unsafe extern "system" fn preview_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            unsafe {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                PREVIEW.with(|p| {
                    if let Some(p) = p.borrow_mut().as_mut() {
                        p.canvas.paint_dc(hdc);
                    }
                });
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_TIMER => {
            unsafe {
                if let Ok(parent) = GetParent(hwnd) {
                    refresh_preview(parent, true);
                }
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Paint one of the buttons or the checkbox.
unsafe fn draw_control(o: &mut Open, d: &DRAWITEMSTRUCT) {
    let p = o.place;
    let (w, h) = (d.rcItem.right - d.rcItem.left, d.rcItem.bottom - d.rcItem.top);
    let id = d.CtlID as i32;
    let label = o.labels.iter().find(|l| l.0 == id).map(|l| l.1.clone()).unwrap_or_default();
    let down = d.itemState.0 & ODS_SELECTED.0 != 0;
    let focus = d.itemState.0 & ODS_FOCUS.0 != 0;
    let f = FontSpec { px: p.s(14.0), weight: FW_NORMAL };
    let c = &mut o.scratch;
    c.resize(w, h);
    c.clear();
    let r = p.s(4.0) as f32;
    if id == ID_CHECK {
        c.fill_rect(0, 0, w, h, p.back());
        let b = p.s(20.0);
        let y = (h - b) / 2;
        if o.checked {
            c.fill_round_rect(0, y, b, b, r, p.accent);
            Icon::Check.draw(c, p.s(2.0), y + p.s(2.0), b - p.s(4.0), on_color(p.accent));
        } else {
            c.fill_round_rect(0, y, b, b, r, p.field());
            c.stroke_round_rect_r(0, y, b, b, r, p.text().alpha(0.5));
        }
        let th = c.measure_text(&label, f).1;
        c.draw_text_clipped(&label, b + p.s(8.0), (h - th) / 2, w - b - p.s(8.0), f, p.text());
        if focus {
            c.stroke_round_rect_r(0, y, b, b, r, p.text());
        }
    } else {
        c.fill_rect(0, 0, w, h, p.footer());
        let primary = id == IDOK.0;
        let (fill, text) = if primary {
            (p.accent.alpha(if down { 0.8 } else { 1.0 }), on_color(p.accent))
        } else if p.light {
            (Color::rgb(0xFF, 0xFF, 0xFF).alpha(if down { 0.5 } else { 1.0 }), p.text())
        } else {
            (Color::rgba(255, 255, 255, if down { 12 } else { 24 }), p.text())
        };
        let i = p.s(3.0);
        c.fill_round_rect(i, i, w - i * 2, h - i * 2, r, fill);
        if !primary {
            c.stroke_round_rect_r(i, i, w - i * 2, h - i * 2, r, p.line());
        }
        let (tw, th) = c.measure_text(&label, f);
        c.draw_text_clipped(&label, ((w - tw) / 2).max(i), (h - th) / 2, w - i * 2, f, text);
        if focus {
            for k in 0..p.s(2.0).max(1) {
                c.stroke_round_rect_r(k, k, w - k * 2, h - k * 2, r + i as f32 - k as f32, p.text());
            }
        }
    }
    c.paint_dc(d.hDC);
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if id == ID_EDIT && code == EN_CHANGE {
                unsafe { refresh_preview(hwnd, false) };
            } else if id == ID_CHECK && code == BN_CLICKED {
                OPEN.with(|o| {
                    if let Some(o) = o.borrow_mut().as_mut() {
                        o.checked = !o.checked;
                    }
                });
                unsafe {
                    if let Ok(c) = GetDlgItem(hwnd, ID_CHECK) {
                        let _ = InvalidateRect(c, None, false);
                    }
                    refresh_preview(hwnd, false);
                }
            } else if id == IDOK.0 {
                let result = unsafe { current(hwnd) };
                RESULT.with(|r| *r.borrow_mut() = Some(result));
                let _ = unsafe { DestroyWindow(hwnd) };
            } else if id == IDCANCEL.0 {
                let _ = unsafe { DestroyWindow(hwnd) };
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = unsafe { DestroyWindow(hwnd) };
            LRESULT(0)
        }
        WM_PAINT => {
            unsafe {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                OPEN.with(|o| {
                    if let Some(o) = o.borrow_mut().as_mut() {
                        o.canvas.paint_dc(hdc);
                    }
                });
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_DRAWITEM if lparam.0 != 0 => {
            unsafe {
                let d = &*(lparam.0 as *const DRAWITEMSTRUCT);
                OPEN.with(|o| {
                    if let Some(o) = o.borrow_mut().as_mut() {
                        draw_control(o, d);
                    }
                });
            }
            LRESULT(1)
        }
        WM_CTLCOLOREDIT => OPEN.with(|o| match o.try_borrow().ok().as_ref().and_then(|o| o.as_ref()) {
            Some(o) => unsafe {
                let rgb = |c: Color| COLORREF(c.r as u32 | (c.g as u32) << 8 | (c.b as u32) << 16);
                let hdc = HDC(wparam.0 as *mut _);
                SetTextColor(hdc, rgb(o.place.text()));
                SetBkColor(hdc, rgb(o.place.field()));
                LRESULT(o.field.0 as isize)
            },
            None => LRESULT(0),
        }),
        // the window has no title bar: it moves by its background
        WM_NCHITTEST => {
            let r = unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
            if r.0 == HTCLIENT as isize { LRESULT(HTCAPTION as isize) } else { r }
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let cls = wide(CLASS);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: GetModuleHandleW(None).map(|h| h.into()).unwrap_or_default(),
            lpszClassName: pcwstr(&cls),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            style: CS_DROPSHADOW,
            ..Default::default()
        };
        std::mem::forget(cls);
        RegisterClassExW(&wc);
        let pcls = wide(PREVIEW_CLASS);
        let pc = WNDCLASSEXW { cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(preview_wndproc), hInstance: wc.hInstance, lpszClassName: pcwstr(&pcls), ..Default::default() };
        std::mem::forget(pcls);
        RegisterClassExW(&pc);
    });
}

/// Make the prompt the foreground window. A plain SetForegroundWindow can be refused once the
/// menu that led here has closed; joining the input of the current foreground thread for a
/// moment lets it through.
unsafe fn take_focus(hwnd: HWND) {
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    unsafe {
        if SetForegroundWindow(hwnd).as_bool() && GetForegroundWindow() == hwnd {
            return;
        }
        let fg = GetForegroundWindow();
        let fg_thread = GetWindowThreadProcessId(fg, None);
        let me = GetCurrentThreadId();
        if fg_thread != 0 && fg_thread != me {
            let _ = AttachThreadInput(me, fg_thread, true);
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
            let _ = AttachThreadInput(me, fg_thread, false);
        }
    }
}

/// Words of `text` in lines of at most `w` px; its own line breaks stay.
fn wrap(c: &mut Canvas, text: &str, w: i32, f: FontSpec) -> Vec<String> {
    let mut out = Vec::new();
    for part in text.split('\n') {
        let mut line = String::new();
        for word in part.split(' ') {
            let longer = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if line.is_empty() || c.measure_text(&longer, f).0 <= w {
                line = longer;
            } else {
                out.push(std::mem::replace(&mut line, word.to_string()));
            }
        }
        out.push(line);
    }
    out
}

/// Where the controls of a dialog go, in client pixels.
#[derive(Default)]
struct Layout {
    w: i32,
    h: i32,
    footer: i32,
    edit: Option<RECT>,
    check: Option<RECT>,
    preview: Option<RECT>,
    ok: RECT,
    cancel: RECT,
}

/// Lay the dialog out and draw all but its controls on `c`.
fn draw(c: &mut Canvas, p: &Place, title: &str, text: &str, edit: bool, check: bool, preview: bool, two: bool) -> Layout {
    let s = |dip: f32| p.s(dip);
    let rect = |x: i32, y: i32, w: i32, h: i32| RECT { left: x, top: y, right: x + w, bottom: y + h };
    let mut l = Layout { w: s(420.0), ..Default::default() };
    let pad = s(24.0);
    let inner = l.w - pad * 2;
    let (ft, fb) = (FontSpec { px: s(20.0), weight: FW_SEMIBOLD }, FontSpec { px: s(14.0), weight: FW_NORMAL });
    let titles = wrap(c, title, inner, ft);
    let lines = wrap(c, text, inner, fb);
    let (th, lh) = (c.measure_text("Ag", ft).1, c.measure_text("Ag", fb).1);
    let title_y = s(22.0);
    let text_y = title_y + th * titles.len() as i32 + s(10.0);
    let mut y = text_y + lh * lines.len() as i32;
    if edit {
        y += s(12.0);
        l.edit = Some(rect(pad, y, inner, s(34.0)));
        y += s(34.0);
    }
    if check {
        y += s(10.0);
        l.check = Some(rect(pad, y, inner, s(26.0)));
        y += s(26.0);
    }
    if preview {
        y += s(10.0);
        l.preview = Some(rect(pad, y, inner, s(52.0)));
        y += s(52.0);
    }
    l.footer = y + s(24.0);
    // the buttons' rectangles leave room for the focus ring
    let (gap, edge, bh) = (s(8.0), s(3.0), s(32.0));
    let bw = (inner - gap) / 2;
    let by = l.footer + s(24.0);
    let button = |x: i32| rect(x - edge, by - edge, bw + edge * 2, bh + edge * 2);
    l.ok = button(if two { pad } else { pad + bw + gap });
    l.cancel = button(pad + bw + gap);
    l.h = by + bh + s(24.0);

    c.resize(l.w, l.h);
    c.fill_rect(0, 0, l.w, l.h, p.back());
    c.fill_rect(0, l.footer, l.w, l.h - l.footer, p.footer());
    c.fill_rect(0, l.footer, l.w, 1, p.line().alpha(0.08));
    for (i, t) in titles.iter().enumerate() {
        c.draw_text(t, pad, title_y + i as i32 * th, ft, p.text());
    }
    for (i, t) in lines.iter().enumerate() {
        c.draw_text(t, pad, text_y + i as i32 * lh, fb, p.text());
    }
    if let Some(r) = l.edit {
        let (w, h, radius) = (r.right - r.left, r.bottom - r.top, s(4.0) as f32);
        c.fill_round_rect(r.left, r.top, w, h, radius, p.field());
        c.stroke_round_rect_r(r.left, r.top, w, h, radius, p.line());
        c.fill_rect(r.left + s(2.0), r.bottom - s(2.0), w - s(4.0), s(2.0), p.accent);
    }
    if crate::util::windows_build() < 22000 {
        // no rounded frame of the system's own: a plain edge
        c.stroke_round_rect_r(0, 0, l.w, l.h, 0.0, p.text().alpha(0.3));
    }
    l
}

/// Ask for a line of text of at most `max_len` characters. None when the user cancels.
pub fn prompt(caption: &str, text: &str, initial: &str, max_len: usize, place: Place, ok: &str, cancel: &str) -> Option<String> {
    prompt_ex(caption, text, initial, max_len, place, ok, cancel, Extras::default()).map(|r| r.0)
}

/// `prompt` with a checkbox under the text box and a preview below (`extras`); gives the text
/// and the checkbox state.
#[allow(clippy::too_many_arguments)]
pub fn prompt_ex(caption: &str, text: &str, initial: &str, max_len: usize, place: Place, ok: &str, cancel: &str, extras: Extras) -> Option<(String, bool)> {
    run(caption, text, Some((initial, max_len)), place, ok, Some(cancel), extras)
}

/// A message with one button, or a question with two: true when the first was chosen.
pub fn ask(caption: &str, text: &str, place: Place, ok: &str, cancel: Option<&str>) -> bool {
    run(caption, text, None, place, ok, cancel, Extras::default()).is_some()
}

#[allow(clippy::too_many_arguments)]
fn run(caption: &str, text: &str, edit: Option<(&str, usize)>, place: Place, ok: &str, cancel: Option<&str>, extras: Extras) -> Option<(String, bool)> {
    if BUSY.with(|b| b.replace(true)) {
        return None;
    }
    let r = unsafe { run_window(caption, text, edit, place, ok, cancel, extras) };
    if let Some(o) = OPEN.with(|o| o.borrow_mut().take()) {
        unsafe {
            let _ = DeleteObject(o.field);
        }
    }
    PREVIEW.with(|p| *p.borrow_mut() = None);
    BUSY.with(|b| b.set(false));
    r
}

#[allow(clippy::too_many_arguments)]
unsafe fn run_window(caption: &str, text: &str, edit: Option<(&str, usize)>, place: Place, ok: &str, cancel: Option<&str>, extras: Extras) -> Option<(String, bool)> {
    register();
    let mut canvas = Canvas::new();
    let l = draw(&mut canvas, &place, caption, text, edit.is_some(), extras.check.is_some(), extras.preview.is_some(), cancel.is_some());
    let s = |dip: f32| place.s(dip);
    unsafe {
        let hinstance: windows::Win32::Foundation::HINSTANCE = GetModuleHandleW(None).map(|h| h.into()).unwrap_or_default();
        let f = place.field();
        let mut labels = vec![(IDOK.0, ok.to_string())];
        labels.extend(cancel.map(|c| (IDCANCEL.0, c.to_string())));
        labels.extend(extras.check.as_ref().map(|c| (ID_CHECK, c.0.clone())));
        OPEN.with(|o| {
            *o.borrow_mut() = Some(Open {
                place,
                canvas,
                scratch: Canvas::new(),
                field: CreateSolidBrush(COLORREF(f.r as u32 | (f.g as u32) << 8 | (f.b as u32) << 16)),
                checked: extras.check.as_ref().map_or(false, |c| c.1),
                labels,
            })
        });
        let cls = wide(CLASS);
        let cap = wide(caption);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(place.above, MONITOR_DEFAULTTONEAREST), &mut mi);
        let work = mi.rcWork;
        let x = (place.above.x - l.w / 2).clamp(work.left, (work.right - l.w).max(work.left));
        let y = (place.above.y - l.h - s(12.0)).clamp(work.top, (work.bottom - l.h).max(work.top));
        let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_CONTROLPARENT, pcwstr(&cls), pcwstr(&cap), WS_POPUP | WS_SYSMENU | WS_CLIPCHILDREN, x, y, l.w, l.h, None, None, hinstance, None).ok()?;
        // DWMWCP_ROUND; unknown to Windows 10 and older, which keep square corners
        let round = 2u32;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
        let child = |class: PCWSTR, label: &str, style: u32, r: RECT, id: i32| -> HWND {
            let l = wide(label);
            CreateWindowExW(WINDOW_EX_STYLE(0), class, pcwstr(&l), WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0 | style), r.left, r.top, r.right - r.left, r.bottom - r.top, hwnd, HMENU(id as isize as *mut _), hinstance, None).unwrap_or_default()
        };
        let mut font = HFONT::default();
        let mut first = HWND::default();
        if let (Some(r), Some((initial, max_len))) = (l.edit, edit) {
            font = CreateFontW(-s(14.0), 0, 0, 0, FW_NORMAL, 0, 0, 0, DEFAULT_CHARSET.0 as u32, OUT_DEFAULT_PRECIS.0 as u32, CLIP_DEFAULT_PRECIS.0 as u32, CLEARTYPE_QUALITY.0 as u32, (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32, windows::core::w!("Segoe UI"));
            let th = s(20.0);
            let top = r.top + (r.bottom - r.top - th) / 2;
            first = child(windows::core::w!("EDIT"), initial, WS_TABSTOP.0 | ES_AUTOHSCROLL as u32, RECT { left: r.left + s(11.0), top, right: r.right - s(11.0), bottom: top + th }, ID_EDIT);
            SendMessageW(first, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
            SendMessageW(first, EM_SETLIMITTEXT, WPARAM(max_len), LPARAM(0));
            SendMessageW(first, EM_SETSEL, WPARAM(0), LPARAM(-1));
        }
        let button = |label: &str, r: RECT, id: i32| child(windows::core::w!("BUTTON"), label, WS_TABSTOP.0 | BS_OWNERDRAW as u32, r, id);
        if let (Some(r), Some((label, _))) = (l.check, &extras.check) {
            button(label, r, ID_CHECK);
        }
        if let (Some(r), Some(draw)) = (l.preview, extras.preview) {
            let pcls = wide(PREVIEW_CLASS);
            let w = child(pcwstr(&pcls), "", 0, r, 0);
            PREVIEW.with(|p| *p.borrow_mut() = Some(Preview { draw, canvas: Canvas::new(), hwnd: w }));
            refresh_preview(hwnd, false);
            SetTimer(w, 1, PREVIEW_TICK_MS, None);
        }
        let ok_button = button(ok, l.ok, IDOK.0);
        if let Some(c) = cancel {
            button(c, l.cancel, IDCANCEL.0);
        }
        if first.is_invalid() {
            first = ok_button;
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        take_focus(hwnd);
        let _ = SetFocus(first);

        RESULT.with(|r| *r.borrow_mut() = None);
        let mut msg = MSG::default();
        while IsWindow(hwnd).as_bool() {
            let r = GetMessageW(&mut msg, None, 0, 0);
            if r.0 == 0 {
                // WM_QUIT while the dialog is open: hand it back to the main loop
                PostQuitMessage(msg.wParam.0 as i32);
                break;
            }
            if r.0 == -1 {
                break;
            }
            // Enter on a button presses that button, not the first one
            if msg.message == WM_KEYDOWN && msg.wParam.0 == 0x0D && IsChild(hwnd, msg.hwnd).as_bool() {
                let id = GetDlgCtrlID(GetFocus());
                if id == IDCANCEL.0 || id == ID_CHECK {
                    SendMessageW(hwnd, WM_COMMAND, WPARAM(id as usize), LPARAM(0));
                    continue;
                }
            }
            if !IsDialogMessageW(hwnd, &msg).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if IsWindow(hwnd).as_bool() {
            let _ = DestroyWindow(hwnd);
        }
        if !font.is_invalid() {
            let _ = DeleteObject(font);
        }
        RESULT.with(|r| r.borrow_mut().take())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(light: bool) -> Place {
        Place { dpi: 96, above: POINT::default(), light, accent: if light { Color::rgb(0x00, 0x5F, 0xB8) } else { Color::rgb(0x60, 0xCD, 0xFF) } }
    }

    #[test]
    fn dialogs_make_room_for_their_controls() {
        let mut c = Canvas::new();
        let long = "word ".repeat(80);
        for two in [false, true] {
            let l = draw(&mut c, &place(true), "Title", &long, true, true, true, two);
            let (e, k, p) = (l.edit.unwrap(), l.check.unwrap(), l.preview.unwrap());
            assert!(e.bottom <= k.top && k.bottom <= p.top && p.bottom <= l.footer && l.footer < l.ok.top && l.ok.bottom < l.h);
            assert_eq!(l.ok.right <= l.cancel.left + 8, two);
        }
    }

    /// The dialogs as pictures, for a look by eye (the controls are drawn as Windows asks).
    #[test]
    #[ignore]
    fn dialog_previews() {
        let _ = std::fs::create_dir_all("target/previews");
        crate::i18n::set_language("ru");
        let t = crate::i18n::t;
        for light in [true, false] {
            let p = place(light);
            for (n, title, text, edit, check, ok, cancel) in [
                ("address", t("dialog.address_title"), t("dialog.address_prompt"), true, false, t("dialog.ok"), Some(t("dialog.cancel"))),
                ("label", crate::i18n::tf("dialog.label_title", &[("name", "rpi5")]), t("dialog.label_prompt"), true, true, t("dialog.ok"), Some(t("dialog.cancel"))),
                ("agents", t("dialog.agents_title"), t("dialog.agents_text"), false, false, t("settings.guide"), Some(t("settings.not_now"))),
                ("latest", t("update.title"), crate::i18n::tf("update.latest", &[("v", "0.3.17")]), false, false, t("dialog.ok"), None),
            ] {
                let mut canvas = Canvas::new();
                let l = draw(&mut canvas, &p, &title, &text, edit, check, check, cancel.is_some());
                canvas.save_bmp(std::path::Path::new(&format!("target/previews/dlg_{n}_{}.bmp", if light { "light" } else { "dark" })), p.back()).unwrap();
                let _ = (ok, l.w);
            }
        }
    }
}
