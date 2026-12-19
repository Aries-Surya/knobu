//! Text snippet expansion & quit protection engines (Milestone 6).

use chrono::Local;

/// Parse `"trigger -> expansion"` snippet entries from config.
pub fn parse_snippets(items: &[String]) -> Vec<(String, String)> {
    items
        .iter()
        .filter_map(|raw| {
            let (trigger, expansion) = raw.split_once("->")?;
            let t = trigger.trim();
            if t.is_empty() {
                None
            } else {
                Some((t.to_string(), expansion.trim().to_string()))
            }
        })
        .collect()
}

/// Expand dynamic date/time placeholders in a snippet template.
pub fn expand_variables(template: &str) -> String {
    let now = Local::now();
    template
        .replace("{datetime}", &now.format("%Y-%m-%d %H:%M").to_string())
        .replace("{date}", &now.format("%Y-%m-%d").to_string())
        .replace("{time}", &now.format("%H:%M").to_string())
        .replace("{year}", &now.format("%Y").to_string())
        .replace("{month}", &now.format("%m").to_string())
        .replace("{day}", &now.format("%d").to_string())
}

/// Double-press confirmation guard for accidental `Ctrl+Q` / `Ctrl+W`.
#[derive(Debug)]
pub struct QuitGuard {
    pub window_ms: u128,
    last_press_ms: Option<u128>,
}

impl QuitGuard {
    pub fn new(window_ms: u128) -> Self {
        Self {
            window_ms,
            last_press_ms: None,
        }
    }

    /// Returns `true` if the quit shortcut should pass through, `false` if blocked (first press).
    pub fn check_press(&mut self, now_ms: u128) -> bool {
        if let Some(prev) = self.last_press_ms {
            if now_ms.saturating_sub(prev) <= self.window_ms {
                self.last_press_ms = None;
                return true;
            }
        }
        self.last_press_ms = Some(now_ms);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_expands_snippets() {
        let items = vec![
            ";hi -> Hello {year}".to_string(),
            "invalid line".to_string(),
            ",rh -> Reached home 🏡".to_string(),
        ];
        let parsed = parse_snippets(&items);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].0, ";hi");
        assert!(expand_variables(&parsed[0].1).starts_with("Hello 20"));
        assert_eq!(parsed[1].1, "Reached home 🏡");
    }

    #[test]
    fn quit_guard_requires_double_press() {
        let mut g = QuitGuard::new(600);
        assert!(!g.check_press(1000));
        assert!(g.check_press(1400));
        // Resets after passing through
        assert!(!g.check_press(1500));
        assert!(!g.check_press(2500));
    }
}
