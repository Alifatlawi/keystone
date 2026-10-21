//! Column widths of a table: as wide as the content wants when that fits,
//! else headers and text cells wrap, then a smaller font, and finally the
//! columns are split into groups that each fit the page (the first column,
//! which names the object, repeated in every group).

use super::look;
use super::text::wrap;
use crate::doc::{Align, Table};
use crate::fonts::{Style, text_width};

/// Horizontal padding inside a cell, each side.
pub(crate) const PAD_X: f64 = 2.5;
/// Vertical padding inside a cell, top and bottom.
pub(crate) const PAD_Y: f64 = 1.6;

/// Columns printed together, with their widths.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ColumnGroup {
    pub cols: Vec<usize>,
    pub widths: Vec<f64>,
}

/// How a table is printed: its font size and column groups.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Prepared {
    pub size: f64,
    pub groups: Vec<ColumnGroup>,
    pub align: Vec<Align>,
}

impl Prepared {
    pub fn line_height(&self) -> f64 {
        self.size * look::LEADING
    }

    /// The lines of each cell of a row (header when `row` is `None`) in a group.
    pub fn cells(&self, table: &Table, group: &ColumnGroup, row: Option<usize>) -> Vec<Vec<String>> {
        let style = if row.is_none() || row.is_some_and(|r| table.style(r) == crate::doc::RowStyle::Bold) { Style::Bold } else { Style::Regular };
        group
            .cols
            .iter()
            .zip(&group.widths)
            .map(|(&c, &w)| {
                let text = match row {
                    None => table.headers.get(c),
                    Some(r) => table.rows[r].get(c),
                };
                wrap(text.map_or("", |s| s.as_str()), w - 2.0 * PAD_X, self.size, style)
            })
            .collect()
    }

    /// Height of a row whose cells have these lines.
    pub fn row_height(&self, cells: &[Vec<String>]) -> f64 {
        let n = cells.iter().map(Vec::len).max().unwrap_or(1).max(1);
        n as f64 * self.line_height() + 2.0 * PAD_Y
    }
}

/// Smallest and wanted width of each column at `size` (padding included).
fn column_widths(table: &Table, size: f64, align: &[Align], width: f64) -> Vec<(f64, f64)> {
    let words = |s: &str, style| s.split_whitespace().map(|w| text_width(w, size, style)).fold(0.0, f64::max);
    (0..table.headers.len())
        .map(|c| {
            let header = &table.headers[c];
            let mut min = words(header, Style::Bold);
            let mut want = text_width(header, size, Style::Bold);
            for (r, row) in table.rows.iter().enumerate() {
                let Some(cell) = row.get(c) else { continue };
                let style = if table.style(r) == crate::doc::RowStyle::Bold { Style::Bold } else { Style::Regular };
                let full = text_width(cell, size, style);
                // Numbers and short labels never wrap; longer text may.
                min = min.max(if align[c] == Align::Right || full < 60.0 { full } else { words(cell, style) });
                want = want.max(full);
            }
            let want = want.min(0.45 * width).max(min);
            (min + 2.0 * PAD_X, want + 2.0 * PAD_X)
        })
        .collect()
}

/// Widths for `cols` that fill at most `width`: the wanted widths when
/// they fit (stretched to the full width when they take most of it), else
/// the smallest widths plus a share of the room left.
fn distribute(cols: &[usize], w: &[(f64, f64)], width: f64) -> Vec<f64> {
    let min: f64 = cols.iter().map(|&c| w[c].0).sum();
    let want: f64 = cols.iter().map(|&c| w[c].1).sum();
    if want <= width {
        let stretch = if want >= 0.55 * width { width / want } else { 1.0 };
        return cols.iter().map(|&c| w[c].1 * stretch).collect();
    }
    let extra = (width - min).max(0.0);
    let spread = want - min;
    cols.iter().map(|&c| w[c].0 + if spread > 0.0 { extra * (w[c].1 - w[c].0) / spread } else { 0.0 }).collect()
}

/// Font size and column groups of `table` in a column `width` wide.
pub(crate) fn prepare(table: &Table, width: f64) -> Prepared {
    let align = table.alignments();
    let all: Vec<usize> = (0..table.headers.len()).collect();
    let mut size = look::TABLE;
    loop {
        let w = column_widths(table, size, &align, width);
        let min: f64 = w.iter().map(|x| x.0).sum();
        if min <= width {
            return Prepared { size, groups: vec![ColumnGroup { widths: distribute(&all, &w, width), cols: all }], align };
        }
        if size <= look::TABLE_MIN + 1e-9 {
            // Column groups: the first column, then as many as fit.
            let mut groups = Vec::new();
            let mut next = 1;
            while next < all.len() || groups.is_empty() {
                let mut cols = vec![0];
                let mut used = w[0].0;
                while next < all.len() && (cols.len() == 1 || used + w[next].0 <= width) {
                    used += w[next].0;
                    cols.push(next);
                    next += 1;
                }
                let widths = distribute(&cols, &w, width);
                groups.push(ColumnGroup { cols, widths });
                if all.len() == 1 {
                    break;
                }
            }
            return Prepared { size, groups, align };
        }
        size = (size - 0.5).max(look::TABLE_MIN);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(cols: usize, rows: usize) -> Table {
        let mut t = Table::new("Test", (0..cols).map(|c| if c == 0 { "Joint".to_string() } else { format!("Value {c} (kN·m)") }).collect());
        for r in 0..rows {
            t.row((0..cols).map(|c| if c == 0 { format!("J{r}") } else { format!("{:.3}", (r * c) as f64 * 1234.5678) }).collect());
        }
        t
    }

    #[test]
    fn narrow_tables_keep_the_large_font_and_fit() {
        let p = prepare(&table(4, 10), 480.0);
        assert_eq!(p.size, look::TABLE);
        assert_eq!(p.groups.len(), 1);
        assert!(p.groups[0].widths.iter().sum::<f64>() <= 480.0 + 1e-6);
        assert_eq!(p.align, vec![Align::Left, Align::Right, Align::Right, Align::Right]);
    }

    #[test]
    fn wide_tables_shrink_then_split_into_groups_repeating_the_first_column() {
        let t = table(30, 5);
        let p = prepare(&t, 480.0);
        assert_eq!(p.size, look::TABLE_MIN);
        assert!(p.groups.len() > 1);
        let mut seen: Vec<usize> = Vec::new();
        for g in &p.groups {
            assert_eq!(g.cols[0], 0);
            assert!(g.widths.iter().sum::<f64>() <= 480.0 + 1e-6, "{:?}", g.widths);
            seen.extend(&g.cols[1..]);
        }
        assert_eq!(seen, (1..30).collect::<Vec<_>>(), "every column once");
    }

    #[test]
    fn header_cells_wrap_in_narrow_columns() {
        let t = table(12, 3);
        let p = prepare(&t, 480.0);
        let g = &p.groups[0];
        let header = p.cells(&t, g, None);
        assert!(header.iter().any(|lines| lines.len() > 1), "{header:?}");
        assert!(p.row_height(&header) > p.row_height(&p.cells(&t, g, Some(0))));
    }
}
