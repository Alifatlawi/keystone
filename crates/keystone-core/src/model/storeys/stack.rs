//! A floor stack as engineers give it: basements, a ground storey, typical
//! storeys and a top storey, or a list of storey heights such as
//! "4.5, 6x3.2, 3"; the level elevations it makes and default level names
//! (Base, B1, Ground, Level 1, …, Roof).
//!
//! Levels are numbered from the bottom: level 0 is the base (the bottom of
//! the lowest storey), level `k` is the floor at the top of storey `k - 1`.
//! A storey takes the name of the level at its top, so a plan "at Level 2"
//! shows the floor of storey "Level 2" and the columns below it.

use super::Storey;

/// Parses storey heights: numbers separated by commas, semicolons or spaces;
/// `n x h`, `n×h`, `n*h` or `n@h` stands for `n` storeys of height `h`.
/// Every height must be positive. The values are returned as typed (the
/// caller converts units).
pub fn parse_heights(text: &str) -> Result<Vec<f64>, String> {
    let mut norm = text.replace('×', "x");
    // "6 x 3.2" → "6x3.2" so that spaces can separate entries.
    for op in ['x', 'X', '*', '@'] {
        while norm.contains(&format!(" {op}")) || norm.contains(&format!("{op} ")) {
            norm = norm.replace(&format!(" {op}"), &op.to_string()).replace(&format!("{op} "), &op.to_string());
        }
    }
    let mut out = Vec::new();
    for tok in norm.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|t| !t.is_empty()) {
        let height = |t: &str| -> Result<f64, String> {
            match t.parse::<f64>() {
                Ok(v) if v.is_finite() && v > 0.0 => Ok(v),
                Ok(_) => Err(format!("'{tok}': a storey height must be positive")),
                Err(_) => Err(format!("'{tok}' is not a height (write e.g. 4.5 or 6x3.2)")),
            }
        };
        match tok.split_once(['x', 'X', '*', '@']) {
            Some((n, h)) => {
                let n: usize = n.parse().map_err(|_| format!("'{tok}': the number of storeys must be a whole number"))?;
                if n == 0 || n > 1000 {
                    return Err(format!("'{tok}': between 1 and 1000 storeys"));
                }
                let h = height(h)?;
                out.extend(std::iter::repeat_n(h, n));
            }
            None => out.push(height(tok)?),
        }
    }
    Ok(out)
}

/// Writes heights back in the short form of [`parse_heights`]: runs of
/// heights that print the same become "n x h" ("4.5, 6x3.2, 3").
pub fn format_heights(heights: &[f64], fmt: impl Fn(f64) -> String) -> String {
    let mut parts: Vec<(usize, String)> = Vec::new();
    for &h in heights {
        let s = fmt(h);
        match parts.last_mut() {
            Some((n, last)) if *last == s => *n += 1,
            _ => parts.push((1, s)),
        }
    }
    parts.into_iter().map(|(n, s)| if n > 1 { format!("{n}x{s}") } else { s }).collect::<Vec<_>>().join(", ")
}

/// The storeys of a building from the ground: heights in m.
#[derive(Debug, Clone, PartialEq)]
pub struct FloorStack {
    /// Elevation of the ground level (the top of the basements), m.
    pub ground: f64,
    /// Basement storey heights from the bottom up (the last one ends at ground level).
    pub basements: Vec<f64>,
    /// Storey heights above ground from the bottom up.
    pub above: Vec<f64>,
}

impl FloorStack {
    /// The usual building: `basements` basement storeys of `basement_height`,
    /// a ground storey, `typical` storeys of `typical_height` and an optional
    /// different top storey.
    pub fn typical(
        ground: f64,
        basements: usize,
        basement_height: f64,
        ground_height: f64,
        typical: usize,
        typical_height: f64,
        top_height: Option<f64>,
    ) -> Self {
        let mut above = vec![ground_height];
        above.extend(std::iter::repeat_n(typical_height, typical));
        if let Some(t) = top_height {
            above.push(t);
        }
        Self { ground, basements: vec![basement_height; basements], above }
    }

    /// Number of storeys (basements included).
    pub fn storey_count(&self) -> usize {
        self.basements.len() + self.above.len()
    }

    /// Elevation of the base: the bottom of the lowest storey.
    pub fn base(&self) -> f64 {
        self.ground - self.basements.iter().sum::<f64>()
    }

    /// Level elevations from the base up (one more than the storeys).
    pub fn levels(&self) -> Vec<f64> {
        let mut z = self.base();
        let mut out = vec![z];
        for h in self.basements.iter().chain(&self.above) {
            z += h;
            out.push(z);
        }
        // The ground level exactly where it was asked for.
        if let Some(g) = out.get_mut(self.basements.len()) {
            *g = self.ground;
        }
        out
    }

    /// Default level names (see [`default_level_names`]).
    pub fn level_names(&self) -> Vec<String> {
        default_level_names(self.basements.len(), self.above.len())
    }

    /// The storeys of the stack with the given level names (`names[k]` for
    /// level `k`; level 0, the base, has no storey). Missing names get the
    /// default ones.
    pub fn storeys(&self, names: &[String]) -> Vec<Storey> {
        let levels = self.levels();
        let defaults = self.level_names();
        (1..levels.len())
            .map(|k| {
                let name = names.get(k).filter(|n| !n.trim().is_empty()).cloned().unwrap_or_else(|| defaults[k].clone());
                Storey::new(name.trim(), levels[k], levels[k] - levels[k - 1])
            })
            .collect()
    }
}

/// Default names of the levels of a building with `basements` storeys below
/// ground and `above` storeys above it, from the base up: "Base", the
/// basement floors "B{n}" … "B1", "Ground" (when there are basements; else
/// the base is the ground), "Level 1", "Level 2", …, and "Roof" for the top.
pub fn default_level_names(basements: usize, above: usize) -> Vec<String> {
    let mut out = vec!["Base".to_string()];
    for j in 1..basements {
        out.push(format!("B{}", basements - j));
    }
    if basements > 0 {
        out.push("Ground".into());
    }
    for k in 1..=above {
        out.push(if k == above { "Roof".into() } else { format!("Level {k}") });
    }
    out
}

/// Default names for existing level elevations (base first): levels below
/// the ground (elevation 0, within `tol`) are basement floors.
pub fn default_names_for_levels(levels: &[f64], tol: f64) -> Vec<String> {
    if levels.is_empty() {
        return Vec::new();
    }
    // The ground: the highest level at or below elevation 0 (the base when all are above).
    let ground = levels.iter().rposition(|&z| z <= tol).unwrap_or(0);
    default_level_names(ground, levels.len() - 1 - ground)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heights_patterns() {
        assert_eq!(parse_heights("4.5, 6x3.2, 3").unwrap(), [vec![4.5], vec![3.2; 6], vec![3.0]].concat());
        assert_eq!(parse_heights("2 x 3; 2*4 1@5 2×1.5").unwrap(), vec![3.0, 3.0, 4.0, 4.0, 5.0, 1.5, 1.5]);
        assert_eq!(parse_heights("  ").unwrap(), Vec::<f64>::new());
        assert!(parse_heights("3, -2").is_err());
        assert!(parse_heights("0x3").is_err());
        assert!(parse_heights("1.5x3").is_err());
        assert!(parse_heights("abc").is_err());
        let f = |v: f64| format!("{v}");
        assert_eq!(format_heights(&parse_heights("4.5, 6x3.2, 3").unwrap(), f), "4.5, 6x3.2, 3");
        assert_eq!(format_heights(&[], f), "");
    }

    #[test]
    fn stack_levels_and_names() {
        let s = FloorStack::typical(0.0, 2, 3.0, 4.5, 3, 3.2, Some(4.0));
        assert_eq!(s.storey_count(), 7);
        assert_eq!(s.base(), -6.0);
        let l = s.levels();
        let want = [-6.0, -3.0, 0.0, 4.5, 7.7, 10.9, 14.1, 18.1];
        assert_eq!(l.len(), want.len());
        for (a, b) in l.iter().zip(want) {
            assert!((a - b).abs() < 1e-12, "{l:?}");
        }
        assert_eq!(s.level_names(), ["Base", "B1", "Ground", "Level 1", "Level 2", "Level 3", "Level 4", "Roof"]);
        let st = s.storeys(&[]);
        assert_eq!(st.len(), 7);
        assert_eq!(st[0].name, "B1");
        assert!((st[0].bottom() + 6.0).abs() < 1e-12 && (st[0].height - 3.0).abs() < 1e-12);
        assert_eq!(st[2].name, "Level 1");
        assert!((st[2].height - 4.5).abs() < 1e-12);
        assert_eq!(st[6].name, "Roof");
        let mut names = s.level_names();
        names[3] = "First floor".into();
        assert_eq!(s.storeys(&names)[2].name, "First floor");
        // No basements: the base is the ground.
        let p = FloorStack::typical(0.0, 0, 3.0, 3.5, 3, 3.5, None);
        assert_eq!(p.levels(), vec![0.0, 3.5, 7.0, 10.5, 14.0]);
        assert_eq!(p.level_names(), ["Base", "Level 1", "Level 2", "Level 3", "Roof"]);
        assert_eq!(default_level_names(1, 1), ["Base", "Ground", "Roof"]);
        assert_eq!(default_names_for_levels(&[-6.0, -3.0, 0.0, 4.5, 8.0], 1e-6), ["Base", "B1", "Ground", "Level 1", "Roof"]);
        assert_eq!(default_names_for_levels(&[0.0, 3.0, 6.0], 1e-6), ["Base", "Level 1", "Roof"]);
        assert_eq!(default_names_for_levels(&[2.0, 5.0], 1e-6), ["Base", "Roof"]);
    }
}
