use super::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
pub const NAMES: [&str; 4] = [
    "Windows Office",
    "Windows Bloat",
    "Windows Tools",
    "Windows Apps",
];
// First field is the persistent rule name. Other fields are exact labels,
// executable names, package names or application IDs. Never use substrings.
const RULES:[&str;4]=[
"Word|Microsoft Word|winword.exe|Microsoft.Office.WINWORD.EXE.15
Excel|Microsoft Excel|excel.exe|Microsoft.Office.EXCEL.EXE.15
PowerPoint|Microsoft PowerPoint|powerpnt.exe|Microsoft.Office.POWERPNT.EXE.15
Outlook|Microsoft Outlook|Outlook (classic)|Outlook (new)|Outlook (klasyczny)|outlook.exe|Microsoft.OutlookForWindows|Microsoft.Office.OUTLOOK.EXE.15
OneNote|Microsoft OneNote|OneNote for Windows 10|onenote.exe|Microsoft.Office.OneNote
Access|Microsoft Access|msaccess.exe
Publisher|Microsoft Publisher|mspub.exe
Microsoft 365|Microsoft Office|Office|Microsoft 365 (Office)|Microsoft 365 Copilot|Microsoft.MicrosoftOfficeHub
Teams|Microsoft Teams|Microsoft Teams (work or school)|MSTeams|ms-teams.exe|teams.exe
OneDrive|Microsoft OneDrive|onedrive.exe|Microsoft.SkyDrive
Visio|Microsoft Visio|visio.exe
Project|Microsoft Project|winproj.exe
Microsoft Office Upload Center|Office Upload Center|Centrum przekazywania pakietu Microsoft Office|msosync.exe",
"Microsoft Copilot|Copilot|Microsoft.Copilot|copilot.exe
Microsoft To Do|Microsoft.Todos|Microsoft To-Do
Power Automate|Power Automate Desktop|Microsoft.PowerAutomateDesktop|PAD.Console.Host.exe
Click to Do|Kliknij, aby wykonać|MicrosoftWindows.Client.CoreAI_cw5n1h2txyewy!ClickToDoApp
Get Started|Wprowadzenie|MicrosoftWindows.Client.CBS_cw5n1h2txyewy!WebExperienceHost
Get Help|Uzyskaj pomoc|Microsoft.GetHelp
Feedback Hub|Centrum opinii|Microsoft.WindowsFeedbackHub
Dev Home|Dev Home (Preview)|Microsoft.Windows.DevHome
Solitaire & Casual Games|Microsoft Solitaire Collection|Microsoft.MicrosoftSolitaireCollection
Microsoft News|Wiadomości|News|Microsoft.BingNews
Weather|Pogoda|MSN Weather|Microsoft.BingWeather
Microsoft Clipchamp|Clipchamp|Clipchamp.Clipchamp
Microsoft Family|Family Safety|Microsoft Family Safety|MicrosoftCorporationII.MicrosoftFamily
Microsoft Whiteboard|Microsoft.Whiteboard
Phone Link|Łącze z telefonem|Twój telefon|Microsoft.YourPhone
Tips|Porady|Wskazówki|Microsoft.Getstarted
Windows Backup|Kopia zapasowa systemu Windows|MicrosoftWindows.Client.CBS_cw5n1h2txyewy!WindowsBackup
Microsoft People|People|Kontakty|Microsoft.People
Microsoft Start|Microsoft.BingStart
Mixed Reality Portal|Portal rzeczywistości mieszanej|Microsoft.MixedReality.Portal",
"Windows Tools|Narzędzia systemu Windows|Microsoft.Windows.AdministrativeTools
Administrative Tools|Windows Administrative Tools|Narzędzia administracyjne
Component Services|Usługi składowe|comexp.msc
Computer Management|Zarządzanie komputerem|compmgmt.msc
Event Viewer|Podgląd zdarzeń|eventvwr.msc|eventvwr.exe
Disk Cleanup|Oczyszczanie dysku|cleanmgr.exe
Defragment and Optimize Drives|Defragmentacja i optymalizacja dysków|dfrgui|dfrgui.exe
iSCSI Initiator|Inicjator iSCSI|iscsicpl.exe
Local Security Policy|Zasady zabezpieczeń lokalnych|secpol.msc
ODBC Data Sources (32-bit)|Źródła danych ODBC (32-bitowe)
ODBC Data Sources (64-bit)|Źródła danych ODBC (64-bitowe)
Performance Monitor|Monitor wydajności|perfmon.exe|perfmon.msc
Print Management|Zarządzanie drukowaniem|printmanagement.msc
Recovery Drive|Dysk odzyskiwania|recoverydrive.exe
Resource Monitor|Monitor zasobów|resmon.exe
Services|Usługi|services.msc
Steps Recorder|Rejestrator kroków|psr.exe
System Configuration|Konfiguracja systemu|msconfig.exe
System Information|Informacje o systemie|msinfo32.exe
Task Scheduler|Harmonogram zadań|taskschd.msc
Windows Memory Diagnostic|Diagnostyka pamięci systemu Windows|mdsched.exe
Windows Defender Firewall with Advanced Security|Zapora Windows Defender z zabezpieczeniami zaawansowanymi|wf.msc
Character Map|Tablica znaków|charmap.exe",
"Settings|Ustawienia|windows.immersivecontrolpanel|SystemSettings.exe
Notepad|Notatnik|Microsoft.WindowsNotepad|notepad.exe
Microsoft Edge|msedge.exe|MSEdge|Microsoft.MicrosoftEdge
Microsoft Store|Sklep Microsoft|Microsoft.WindowsStore
Calculator|Kalkulator|Microsoft.WindowsCalculator|calc.exe
Paint|Microsoft.Paint|mspaint.exe
Photos|Zdjęcia|Microsoft.Windows.Photos
Camera|Aparat|Microsoft.WindowsCamera
Clock|Zegar|Microsoft.WindowsAlarms
Snipping Tool|Narzędzie Wycinanie|Microsoft.ScreenSketch|SnippingTool.exe
Sticky Notes|Notatki samoprzylepne|Microsoft.MicrosoftStickyNotes
Sound Recorder|Rejestrator dźwięku|Microsoft.WindowsSoundRecorder
Media Player|Odtwarzacz multimedialny|Microsoft.ZuneMusic
Windows Media Player Legacy|Windows Media Player|Microsoft.Windows.MediaPlayer32|wmplayer.exe
Quick Assist|Szybka pomoc|MicrosoftCorporationII.QuickAssist
Remote Desktop Connection|Podłączanie pulpitu zdalnego|mstsc.exe
Xbox|Microsoft.GamingApp|Microsoft.XboxApp
Game Bar|Xbox Game Bar|Microsoft.XboxGamingOverlay"
];
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub enabled: bool,
    removed: BTreeSet<String>,
    custom: BTreeMap<String, String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Filters(pub [Group; 4]);
impl Default for Filters {
    fn default() -> Self {
        Self(std::array::from_fn(|i| Group {
            enabled: i == 1,
            ..Default::default()
        }))
    }
}
fn canonical(line: &str) -> &str {
    line.split('|').next().unwrap()
}
pub fn identify(name: &str, target: &str) -> Option<(usize, &'static str)> {
    use std::sync::OnceLock;
    static IDS: OnceLock<HashMap<String, (usize, &'static str)>> = OnceLock::new();
    let ids = IDS.get_or_init(|| {
        let mut map = HashMap::new();
        for (i, rules) in RULES.iter().enumerate() {
            for line in rules.lines() {
                for alias in line.split('|') {
                    map.insert(alias.to_lowercase(), (i, canonical(line)));
                }
            }
        }
        map
    });
    let leaf = target.rsplit(['\\', '/']).next()?.to_lowercase();
    let package = leaf
        .split_once('!')
        .and_then(|(id, _)| id.rsplit_once('_'))
        .map(|(id, _)| id);
    let lookup = |key: &str| ids.get(key).copied();
    lookup(&leaf)
        .or_else(|| package.and_then(lookup))
        .or_else(|| lookup(&name.to_lowercase()))
}
impl Filters {
    pub fn excludes(&self, app: &Entry, pins: &[String]) -> bool {
        !pins.contains(&app.target)
            && self
                .0
                .iter()
                .enumerate()
                .any(|(i, g)| g.enabled && g.contains(i, app))
    }
}
impl Group {
    fn contains(&self, i: usize, app: &Entry) -> bool {
        app.rule
            .is_some_and(|(group, id)| group == i && !self.removed.contains(id))
            || self.custom.contains_key(&app.target)
    }
    fn add(&mut self, i: usize, app: &Entry) {
        if let Some((group, id)) = app.rule
            && group == i
        {
            self.removed.remove(id);
        } else {
            self.custom.insert(app.target.clone(), app.name.clone());
        }
    }
    fn members(&self, i: usize) -> Vec<Member> {
        RULES[i]
            .lines()
            .filter(|line| !self.removed.contains(canonical(line)))
            .map(|line| Member {
                label: canonical(line).into(),
                id: canonical(line).into(),
                detail: "Default".into(),
                terms: line.into(),
                builtin: true,
            })
            .chain(self.custom.iter().map(|(target, name)| Member {
                label: name.clone(),
                id: target.clone(),
                detail: "Custom".into(),
                terms: name.clone(),
                builtin: false,
            }))
            .collect()
    }
}
struct Member {
    label: String,
    id: String,
    detail: String,
    terms: String,
    builtin: bool,
}

#[derive(Default)]
pub struct Browser {
    group: Option<usize>,
    picking: bool,
    typing: bool,
    field: Option<Entity<TextInput>>,
    scroll: ScrollHandle,
    pub assign: Option<(String, String)>,
}

impl Browser {
    pub(super) fn footer(&self) -> (&'static str, Option<&'static str>) {
        if self.typing {
            ("Enter  Show matches     Esc  Leave search", None)
        } else if self.group.is_some() {
            ("/  Search     Esc  Back     Enter  Select", None)
        } else if self.assign.is_some() {
            ("Choose a group to add this app.", None)
        } else {
            (
                "Pins and open windows stay visible.",
                Some("Reset all to defaults"),
            )
        }
    }
}
impl LauncheR {
    fn filter_items(&self, cx: &App) -> Vec<Member> {
        let e = self.options.as_ref().unwrap();
        let b = &e.browser;
        let Some(i) = b.group else { return vec![] };
        let group = &e.config.filters.0[i];
        let q = b
            .field
            .as_ref()
            .map(|f| f.read(cx).content.trim().to_lowercase())
            .unwrap_or_default();
        let mut items = if b.picking {
            self.entries
                .iter()
                .map(|a| Member {
                    label: a.prefs.label(&a.name),
                    id: a.target.clone(),
                    detail: if group.contains(i, a) {
                        "Added"
                    } else {
                        "＋ Add"
                    }
                    .into(),
                    terms: format!("{} {}", a.name, a.rule.map_or("", |(_, id)| id)),
                    builtin: false,
                })
                .collect()
        } else {
            group.members(i)
        };
        items.retain(|m| {
            q.is_empty()
                || m.terms.to_lowercase().contains(&q)
                || m.label.to_lowercase().contains(&q)
        });
        items
    }
    fn filter_page(
        &mut self,
        group: Option<usize>,
        picking: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let e = self.options.as_mut().unwrap();
        let previous = e.browser.group.unwrap_or(0);
        e.browser = Browser {
            group,
            picking,
            ..Default::default()
        };
        e.row = if group.is_some() { 0 } else { previous };
        e.column = if group.is_some() { 0 } else { 1 };
        e.in_rows = true;
        e.header = None;
        if group.is_some() {
            let field = cx.new(TextInput::new);
            field.update(cx, |v, cx| v.set_value(String::new(), "Find an app", w, cx));
            cx.observe(&field, |this, _, cx| {
                if let Some(e) = this.options.as_mut()
                    && e.browser.typing
                {
                    e.row = 0;
                    e.browser.scroll.set_offset(Point::default());
                    cx.notify()
                }
            })
            .detach();
            e.browser.field = Some(field);
        }
        w.focus(&self.options_focus, cx);
        cx.notify()
    }
    pub(super) fn filter_back(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(e) = self.options.as_mut() else {
            return false;
        };
        if e.tab != options::Tab::Filters {
            return false;
        }
        if e.browser.typing {
            e.browser.typing = false;
            w.focus(&self.options_focus, cx);
            cx.notify();
            return true;
        }
        if let Some(i) = e.browser.group {
            let group = e.browser.picking.then_some(i);
            self.filter_page(group, false, w, cx);
            return true;
        }
        if e.browser.assign.take().is_some() {
            e.row = 0;
            e.column = 0;
            cx.notify();
            return true;
        }
        false
    }
    fn filter_action(&mut self, row: usize, col: usize, w: &mut Window, cx: &mut Context<Self>) {
        let items = self.filter_items(cx);
        let e = self.options.as_mut().unwrap();
        e.header = None;
        e.in_rows = true;
        e.row = row;
        e.column = col;
        e.browser.typing = false;
        w.focus(&self.options_focus, cx);
        if let Some(i) = e.browser.group {
            let picking = e.browser.picking;
            if row == 0 {
                match col {
                    0 => {
                        self.filter_back(w, cx);
                        return;
                    }
                    1 => {
                        e.browser.typing = true;
                        w.focus(&e.browser.field.as_ref().unwrap().focus_handle(cx), cx)
                    }
                    2 => {
                        self.filter_page(Some(i), true, w, cx);
                        return;
                    }
                    _ => {
                        e.remember();
                        e.config.filters.0[i] = Filters::default().0[i].clone();
                        self.filter_page(Some(i), false, w, cx);
                        return;
                    }
                }
            } else if let Some(item) = items.get(row - 1) {
                if picking {
                    let Some(app) = self.entries.iter().find(|a| a.target == item.id) else {
                        return;
                    };
                    if !e.config.filters.0[i].contains(i, app) {
                        e.remember();
                        e.config.filters.0[i].add(i, app)
                    }
                } else {
                    e.remember();
                    let g = &mut e.config.filters.0[i];
                    if item.builtin {
                        g.removed.insert(item.id.clone());
                    } else {
                        g.custom.remove(&item.id);
                    }
                    e.row = e.row.min(items.len() - 1);
                    e.column = 0;
                }
            }
        } else if let Some((target, _)) = &e.browser.assign {
            if let Some(app) = self.entries.iter().find(|a| &a.target == target)
                && row < 4
            {
                e.remember();
                e.config.filters.0[row].add(row, app);
                e.browser.assign = None;
                e.column = 0;
                e.message = Some(if e.config.filters.0[row].enabled {
                    "Added. Save to apply. Pins stay visible."
                } else {
                    "Added to an off group. Switch it on to filter."
                });
            }
        } else if row == 4 {
            e.remember();
            e.config.filters = Filters::default();
            e.column = 0
        } else if col == 0 {
            e.remember();
            e.config.filters.0[row].enabled ^= true
        } else {
            self.filter_page(Some(row), false, w, cx);
            return;
        }
        cx.notify()
    }
    pub(super) fn filter_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let e = self.options.as_ref().unwrap();
        if e.tab != options::Tab::Filters {
            return false;
        }
        let raw = event.keystroke.key.as_str();
        if e.browser.typing {
            if matches!(raw, "escape" | "down" | "up" | "enter") {
                let any = !self.filter_items(cx).is_empty();
                let e = self.options.as_mut().unwrap();
                e.browser.typing = false;
                e.row = usize::from(any && matches!(raw, "down" | "enter"));
                e.column = if e.row == 0 { 1 } else { 0 };
                w.focus(&self.options_focus, cx);
                cx.stop_propagation();
                cx.notify()
            }
            return true;
        }
        if e.header.is_some() || !e.in_rows || raw == "escape" || event.keystroke.modifiers.control
        {
            return false;
        }
        if matches!(raw, "w" | "up") && e.row == 0 {
            return false;
        }
        let last = if e.browser.group.is_some() {
            self.filter_items(cx).len()
        } else if e.browser.assign.is_some() {
            3
        } else {
            4
        };
        let e = self.options.as_mut().unwrap();
        e.row = e.row.min(last);
        let cols = if e.browser.group.is_some() {
            if e.row != 0 {
                1
            } else if e.browser.picking {
                2
            } else {
                4
            }
        } else if e.row == 4 || e.browser.assign.is_some() {
            1
        } else {
            2
        };
        match raw {
            "down" | "s" | "up" | "w" => {
                let up = matches!(raw, "up" | "w");
                e.row = if up {
                    e.row.saturating_sub(1)
                } else {
                    (e.row + 1) % (last + 1)
                };
                if e.browser.group.is_some() || e.row == 4 {
                    e.column = 0
                }
                if e.row > 0 && e.browser.group.is_some() {
                    e.browser.scroll.scroll_to_item(e.row - 1)
                }
            }
            "left" | "a" | "right" | "d" => {
                e.column = (e.column
                    + if matches!(raw, "a" | "left") {
                        cols - 1
                    } else {
                        1
                    })
                    % cols
            }
            "/" if e.browser.group.is_some() => self.filter_action(0, 1, w, cx),
            "space" | "enter" if !event.is_held => {
                let (row, col) = (e.row, e.column % cols);
                self.filter_action(row, col, w, cx)
            }
            _ => {}
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
    pub(super) fn filters_view(&self, cx: &Context<Self>) -> AnyElement {
        let e = self.options.as_ref().unwrap();
        let b = &e.browser;
        let t = e.theme;
        let active = |r, c| e.in_rows && e.row == r && e.column == c;
        let button = |r: usize, c: usize| {
            div()
                .id(("filter-action", r * 5 + c))
                .flex()
                .items_center()
                .h(px(30.))
                .rounded(px(5.))
                .px_2()
                .cursor_pointer()
                .when(
                    active(r, c) && (b.group.is_some() || b.assign.is_none()),
                    |d| d.bg(t.selection()).border_1().border_color(t.accent()),
                )
                .hover(move |d| d.bg(t.hover()))
                .on_click(cx.listener(move |this, _, w, cx| this.filter_action(r, c, w, cx)))
        };
        let mut panel = options::section();
        if let Some(i) = b.group {
            let items = self.filter_items(cx);
            panel = panel.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_xs()
                    .text_color(t.muted())
                    .child(format!(
                        "{}   /   {} ({})",
                        NAMES[i],
                        if b.picking {
                            "Add applications"
                        } else {
                            "Members"
                        },
                        items.len()
                    )),
            );
            let mut toolbar = div()
                .flex()
                .items_center()
                .gap_1()
                .text_xs()
                .child(button(0, 0).child("‹ Back"));
            let field = b.field.as_ref().unwrap();
            toolbar = toolbar.child(if b.typing {
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .px_2()
                    .border_1()
                    .border_color(t.accent())
                    .rounded(px(5.))
                    .child(field.clone())
                    .into_any_element()
            } else {
                let q = field.read(cx).content.to_string();
                button(0, 1)
                    .flex_1()
                    .min_w_0()
                    .bg(if active(0, 1) {
                        t.selection()
                    } else {
                        t.hover().into()
                    })
                    .child(div().truncate().child(if q.is_empty() {
                        "Search…".into()
                    } else {
                        q
                    }))
                    .into_any_element()
            });
            if !b.picking {
                toolbar = toolbar
                    .child(
                        button(0, 2)
                            .text_color(t.accent())
                            .child("+ Add application"),
                    )
                    .child(button(0, 3).child("Reset group"))
            }
            let mut list = div()
                .id("filter-members")
                .overflow_y_scroll()
                .track_scroll(&b.scroll)
                .flex_1()
                .min_h_0();
            if items.is_empty() {
                list = list.child(div().p_3().text_color(t.muted()).child("No matching apps"))
            }
            for (j, m) in items.into_iter().enumerate() {
                list = list.child(
                    button(j + 1, 0)
                        .w_full()
                        .gap_2()
                        .child(div().flex_1().truncate().child(m.label))
                        .child(div().text_xs().text_color(t.muted()).child(m.detail))
                        .when(!b.picking, |d| {
                            d.child(div().text_xs().text_color(t.accent()).child("Remove"))
                        }),
                )
            }
            panel.child(toolbar).child(list).into_any_element()
        } else {
            for (i, name) in NAMES.iter().enumerate() {
                let g = &e.config.filters.0[i];
                let count = RULES[i]
                    .lines()
                    .filter(|line| !g.removed.contains(canonical(line)))
                    .count()
                    + g.custom.len();
                let mut line = e.setting_row(i).child(
                    button(i, 0)
                        .flex_1()
                        .min_w_0()
                        .px_0()
                        .gap_2()
                        .child(options::label(*name))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(t.muted())
                                .child(format!("{count} rules")),
                        )
                        .child(options::switch(t, g.enabled)),
                );
                if b.assign.is_none() {
                    line = line.child(
                        options::control(t, ("edit-group", i), active(i, 1))
                            .child("Edit")
                            .on_click(
                                cx.listener(move |this, _, w, cx| this.filter_action(i, 1, w, cx)),
                            ),
                    )
                } else {
                    line = line.child(
                        options::control(t, ("assign-group", i), false)
                            .child("Add")
                            .on_click(
                                cx.listener(move |this, _, w, cx| this.filter_action(i, 0, w, cx)),
                            ),
                    )
                }
                panel = panel.child(line);
            }
            panel.into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Entry, Filters, identify};
    fn entry(name: &str) -> Entry {
        Entry::new(name.into(), format!("{name}.lnk"))
    }
    #[test]
    fn approved_defaults_and_localized_names() {
        let filters = Filters::default();
        for name in [
            "Pogoda",
            "Microsoft To Do",
            "Power Automate",
            "Copilot",
            "Windows Backup",
            "Wiadomości",
        ] {
            assert!(filters.excludes(&entry(name), &[]), "{name}")
        }
        for name in [
            "Word",
            "Windows Tools",
            "Notatnik",
            "Settings",
            "Xbox",
            "Game Bar",
        ] {
            assert!(!filters.excludes(&entry(name), &[]), "{name}");
            assert!(entry(name).rule.is_some())
        }
        assert_eq!(
            identify(
                "custom name",
                r"shell:AppsFolder\Microsoft.Todos_8wekyb3d8bbwe!App"
            ),
            Some((1, "Microsoft To Do"))
        );
        assert_eq!(
            identify("custom name", r"C:\Office\WINWORD.EXE"),
            Some((0, "Word"))
        );
    }
    #[test]
    fn protected_apps_and_pins() {
        let mut f = Filters::default();
        for g in &mut f.0 {
            g.enabled = true
        }
        for name in [
            "Command Prompt",
            "Windows PowerShell",
            "PowerShell",
            "Windows PowerShell ISE 5.1",
            "Terminal",
            "WSL",
            "Control Panel",
            "Task Manager",
            "Registry Editor",
            "File Explorer",
            "Windows Security",
            "Visual Studio Code",
            "LibreOffice Writer",
            "WordPad",
            "Microsoft Edge Dev",
            "Copilot Helper",
            "WSL Settings",
            "TaskE",
        ] {
            assert!(!f.excludes(&entry(name), &[]), "{name}");
        }
        let app = entry("Microsoft To Do");
        assert!(!f.excludes(&app, std::slice::from_ref(&app.target)));
    }
    #[test]
    fn custom_membership_roundtrip_and_reset() {
        let mut f = Filters::default();
        let custom = entry("Test App");
        let app = entry("Pogoda");
        f.0[1].removed.insert("Weather".into());
        f.0[1].add(1, &custom);
        let mut f: Filters = serde_json::from_slice(&serde_json::to_vec(&f).unwrap()).unwrap();
        assert!(!f.excludes(&app, &[]));
        assert!(f.excludes(&custom, &[]));
        f.0[1].add(1, &app);
        assert!(f.excludes(&app, &[]));
        f.0[1] = Filters::default().0[1].clone();
        assert_eq!(f, Filters::default());
    }
    #[test]
    fn old_configuration_gets_filters() {
        let c: crate::results::Config =
            serde_json::from_str(r#"{"order":["Apps"],"plugins":[],"count":13}"#).unwrap();
        assert_eq!(c.count, 13);
        assert_eq!(c.filters, Filters::default());
    }
}
