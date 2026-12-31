use crate::shell;
use std::collections::BTreeMap;
use windows::core::w;

pub struct Mode {
    pub enabled: bool,
    pub(crate) rules: BTreeMap<String, bool>,
}
fn known(key: &str) -> bool {
    let path = key.to_ascii_lowercase();
    let exe = path.rsplit('\\').next().unwrap_or("");
    if matches!(
        exe,
        "steam.exe"
            | "steamwebhelper.exe"
            | "epicgameslauncher.exe"
            | "eadesktop.exe"
            | "launcher.exe"
            | "uninstall.exe"
            | "robloxstudiobeta.exe"
    ) || exe.contains("crashreport")
    {
        return false;
    }
    matches!(
        exe,
        "robloxplayerbeta.exe"
            | "cs2.exe"
            | "valorant-win64-shipping.exe"
            | "league of legends.exe"
            | "gta5.exe"
            | "gta5_enhanced.exe"
            | "rdr2.exe"
            | "overwatch.exe"
            | "tslgame.exe"
            | "r5apex.exe"
            | "eldenring.exe"
            | "cyberpunk2077.exe"
            | "minecraft.windows.exe"
            | "fortniteclient-win64-shipping.exe"
            | "rocketleague.exe"
            | "fc25.exe"
            | "fc26.exe"
            | "dota2.exe"
            | "eurotrucks2.exe"
            | "rainbowsix.exe"
    ) || exe.ends_with("-win64-shipping.exe")
        || path.starts_with("microsoft.minecraft")
        || (exe.ends_with(".exe")
            && [
                r"\steamapps\common\",
                r"\epic games\",
                r"\xboxgames\",
                r"\ea games\",
            ]
            .iter()
            .any(|dir| path.contains(dir)))
}
impl Mode {
    pub fn load() -> Self {
        let rules = shell::read_setting(shell::SETTINGS, w!("GameRules"))
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Self {
            enabled: shell::read_setting(shell::SETTINGS, w!("GameMode")).as_deref() != Some("0"),
            rules,
        }
    }
    pub fn active(
        &self,
        front: windows::Win32::Foundation::HWND,
        open: &[shell::AppWindow],
    ) -> bool {
        self.enabled
            && !front.is_invalid()
            && open.iter().any(|a| a.hwnd == front && self.marked(&a.key))
    }
    pub fn marked(&self, key: &str) -> bool {
        self.rules.get(key).copied().unwrap_or_else(|| known(key))
    }
    pub fn toggle(&mut self) {
        self.enabled = !self.enabled;
        shell::write_setting(
            shell::SETTINGS,
            w!("GameMode"),
            if self.enabled { "1" } else { "0" },
        );
    }
    pub fn flip(&mut self, key: String) {
        let value = !self.marked(&key);
        if value == known(&key) {
            self.rules.remove(&key);
        } else {
            self.rules.insert(key, value);
        }
        if let Ok(data) = serde_json::to_string(&self.rules) {
            shell::write_setting(shell::SETTINGS, w!("GameRules"), &data);
        }
    }
}
#[test]
fn detection() {
    assert!(known(r"C:\Games\RobloxPlayerBeta.exe"));
    assert!(known(r"D:\SteamLibrary\steamapps\common\Game\game.exe"));
    assert!(!known(r"C:\Program Files\Steam\steam.exe"));
    assert!(!known(r"C:\Games\RobloxStudioBeta.exe"));
    assert!(!known(r"C:\apps\chrome.exe"));
    let m = Mode {
        enabled: true,
        rules: BTreeMap::from([("cs2.exe".into(), false), ("custom.exe".into(), true)]),
    };
    assert!(!m.marked("cs2.exe"));
    assert!(m.marked("custom.exe"));
}

#[test]
fn alt_tab() {
    use windows::Win32::Foundation::HWND;
    let game = HWND(1usize as _);
    let browser = HWND(2usize as _);
    let apps = [
        shell::AppWindow {
            hwnd: game,
            key: "cs2.exe".into(),
        },
        shell::AppWindow {
            hwnd: browser,
            key: "chrome.exe".into(),
        },
    ];
    let mut m = Mode {
        enabled: true,
        rules: BTreeMap::new(),
    };
    assert!(m.active(game, &apps));
    assert!(!m.active(browser, &apps));
    assert!(m.active(game, &apps));
    m.enabled = false;
    assert!(!m.active(game, &apps));
}
