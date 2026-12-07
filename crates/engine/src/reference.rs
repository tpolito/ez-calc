//! The in-app reference: everything the engine supports, as data.
//!
//! The desktop app's reference window and `ez-calc-cli --reference` render
//! this. Every [`Example`] is evaluated by the engine tests
//! (`tests/reference.rs`) and must produce exactly the listed results, so the
//! reference can't drift from what the engine actually does.

/// One example: an expression (or a small multi-line snippet evaluated as a
/// sheet) and the result shown for each of its lines.
#[derive(Debug, Clone, Copy)]
pub struct Example {
    /// Source text; lines separated by `\n`.
    pub expr: &'static str,
    /// Expected result of each line, separated by `\n` (empty = no result).
    pub result: &'static str,
    /// Short explanation (may be empty).
    pub note: &'static str,
}

impl Example {
    /// `(line, expected result)` pairs.
    pub fn lines(&self) -> impl Iterator<Item = (&'static str, &'static str)> {
        let mut results = self.result.split('\n');
        self.expr.split('\n').map(move |line| (line, results.next().unwrap_or("")))
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Item {
    Example(Example),
    /// A category of units and the names fend accepts for them (`, `-separated).
    Units { category: &'static str, units: &'static str },
    /// A keyboard shortcut and what it does.
    Key { keys: &'static str, action: &'static str },
}

#[derive(Debug, Clone, Copy)]
pub struct Section {
    pub title: &'static str,
    /// Introductory sentence (may be empty).
    pub blurb: &'static str,
    pub items: &'static [Item],
}

const fn ex(expr: &'static str, result: &'static str, note: &'static str) -> Item {
    Item::Example(Example { expr, result, note })
}

const fn units(category: &'static str, units: &'static str) -> Item {
    Item::Units { category, units }
}

const fn key(keys: &'static str, action: &'static str) -> Item {
    Item::Key { keys, action }
}

pub const SECTIONS: &[Section] = &[
    Section {
        title: "Basics",
        blurb: "Type a calculation on any line; its result appears at the end of the line.",
        items: &[
            ex("2 + 3 * 4", "14", "usual precedence"),
            ex("(2 + 3) * 4", "20", ""),
            ex("10 / 4", "2.5", ""),
            ex("2 ^ 10", "1,024", "power"),
            ex("6 × 7", "42", "× and ÷ work too"),
            ex("84 ÷ 4", "21", ""),
            ex("2 x 3", "6", "x between numbers means times"),
            ex("1,234.5 + 1", "1,235.5", "thousands separators"),
            ex("1e3", "1,000", "scientific notation"),
            ex("5!", "120", "factorial"),
            ex("0xff to decimal", "255", "hex (0x) and binary (0b)"),
            ex("255 to hex", "ff", ""),
            ex("1/3 to fraction", "1/3", ""),
            ex("0.75 to fraction", "3/4", ""),
            ex("sqrt 2", "1.4142", "also cbrt, ln, log10, sin, cos, abs, round…"),
            ex("2 * pi", "6.2832", "constants pi and e"),
            ex("e ^ 2", "7.3891", ""),
            ex("10 / 3 to 2 dp", "3.33", "round to N decimal places"),
        ],
    },
    Section {
        title: "Percentages",
        blurb: "",
        items: &[
            ex("20% of 85", "17", ""),
            ex("$50 + 10%", "$55.00", "add a percentage of the left side"),
            ex("$50 - 10%", "$45.00", ""),
            ex("20% off $120", "$96.00", "discount"),
            ex("15% on $80", "$92.00", "markup"),
            ex("85 * 20%", "17", ""),
        ],
    },
    Section {
        title: "Currency",
        blurb: "US dollars ($ or USD) work today. Other currencies (€ £ ¥, EUR, GBP…) are recognised \
                but have no exchange rates yet, so their lines show no result until live rates land.",
        items: &[
            ex("$12.50 * 4", "$50.00", ""),
            ex("10 USD + $5", "$15.00", "ISO code or symbol"),
            ex("$25k", "$25,000.00", "k = thousand"),
            ex("$2.5m", "$2,500,000.00", "m = million"),
            ex("$1bn", "$1,000,000,000.00", "bn = billion"),
        ],
    },
    Section {
        title: "Units & conversions",
        blurb: "Convert with to, in or as. Units combine in arithmetic (km/h, m^2). \
                These are common ones; fend knows many more.",
        items: &[
            ex("5 km to miles", "3.1069 miles", ""),
            ex("6 feet in cm", "182.88 cm", ""),
            ex("70 kg as lb", "154.3236 lbs", ""),
            ex("12 in to cm", "30.48 cm", "a number followed by in means inches"),
            ex("100 °F to °C", "37.7778 °C", ""),
            ex("90 minutes to hours", "1.5 hours", ""),
            ex("60 mph to km/h", "96.5606 km / h", ""),
            ex("1 GiB to bytes", "1,073,741,824 bytes", ""),
            ex("1 acre to m^2", "4,046.8564 m^2", ""),
            ex("2 litres to cups", "8.4535 cups", ""),
            units("Length", "mm, cm, m, km, inch, ft, foot, yard, mile, nmi"),
            units("Mass", "mg, g, kg, tonne, oz, lb, stone"),
            units("Volume", "ml, l, litre, tsp, tbsp, cup, floz, pint, quart, gallon"),
            units("Temperature", "°C, °F, K, celsius, fahrenheit, kelvin"),
            units("Time", "ms, s, sec, min, minute, hour, h, day, week, month, year"),
            units("Speed", "m/s, km/h, kph, mph, knot"),
            units("Data", "bit, byte, B, kB, MB, GB, TB, KiB, MiB, GiB"),
            units("Area", "m^2, km^2, ft^2, sqft, acre, hectare"),
        ],
    },
    Section {
        title: "Variables & references",
        blurb: "sum and total add up the values of the current block; a blank line or a # header \
                starts a new block.",
        items: &[
            ex("rent = $1,200\nrent / 2", "$1,200.00\n$600.00", "name = value"),
            ex("10\nprev * 2\nans + 1", "10\n20\n21", "prev / ans: the previous result"),
            ex("10\n20\nsum\n\n5\ntotal", "10\n20\n30\n\n5\n5", "per block"),
            ex("100\n50\nline1 + line2\nline 1 * 2", "100\n50\n150\n200", "the result of line N"),
        ],
    },
    Section {
        title: "Notes & labels",
        blurb: "Lines that aren't calculations are ignored, so a sheet can be prose with numbers in it.",
        items: &[
            ex("# Trip budget", "", "header (also resets sum)"),
            ex("// just a comment", "", "comment line"),
            ex("2 + 2 // four", "4", "trailing comment"),
            ex("Hotel: $480", "$480.00", "label: value"),
            ex("$10 for lunch + 15% tip", "$11.50", "filler words are skipped"),
            ex("Remember to book the train", "", "prose is ignored"),
        ],
    },
    Section {
        title: "Keyboard",
        blurb: "",
        items: &[
            key("Click a result", "Copy it to the clipboard"),
            key("Ctrl/Cmd + ,", "Settings"),
            key("F1", "This reference"),
            key("Esc, Ctrl/Cmd + W", "Close this reference"),
            key("Ctrl/Cmd + F", "Search"),
            key("Ctrl+Z, Ctrl+Y", "Undo, redo (Cmd+Z, Cmd+Shift+Z on macOS)"),
            key("Ctrl/Cmd + Q", "Quit"),
        ],
    },
    Section {
        title: "Vim mode",
        blurb: "Enable in Settings. Counts work (3j, 2dw); the footer shows the mode.",
        items: &[
            key("Esc, Ctrl+[", "Normal mode"),
            key("i a I A o O", "Insert mode"),
            key("v V", "Visual / visual line"),
            key("h j k l w b e W B E", "Move"),
            key("0 ^ $ gg G + -", "Line start/end, first/last line"),
            key("d c y + motion", "Delete / change / yank (dd cc yy, diw, caw…)"),
            key("x X D C s S Y r", "Edit at the cursor"),
            key("p P J", "Paste, join lines"),
            key("u Ctrl+R", "Undo / redo"),
            key("/ n N", "Search, next / previous match"),
        ],
    },
];

/// The reference as plain text (`ez-calc-cli --reference`).
pub fn to_text() -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for (i, section) in SECTIONS.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let _ = writeln!(out, "{}\n{}", section.title, "=".repeat(section.title.chars().count()));
        if !section.blurb.is_empty() {
            let _ = writeln!(out, "{}", section.blurb);
        }
        let width = section
            .items
            .iter()
            .flat_map(|item| match item {
                Item::Example(e) => e.expr.split('\n').map(|l| l.chars().count()).max(),
                Item::Units { category, .. } => Some(category.chars().count() + 1),
                Item::Key { keys, .. } => Some(keys.chars().count()),
            })
            .max()
            .unwrap_or(0);
        let result_width = section
            .items
            .iter()
            .flat_map(|item| match item {
                Item::Example(e) => e.result.split('\n').map(|r| r.chars().count()).max(),
                _ => None,
            })
            .max()
            .unwrap_or(0);
        for item in section.items {
            match item {
                Item::Example(e) => {
                    let lines: Vec<_> = e.lines().collect();
                    for (n, (line, result)) in lines.iter().enumerate() {
                        let mut row = format!("  {line:<width$}");
                        if !result.is_empty() {
                            let _ = write!(row, "  │ {result:<result_width$}");
                        } else if n + 1 == lines.len() && !e.note.is_empty() {
                            let _ = write!(row, "    {:<result_width$}", "");
                        }
                        if n + 1 == lines.len() && !e.note.is_empty() {
                            let _ = write!(row, "  — {}", e.note);
                        }
                        let _ = writeln!(out, "{}", row.trim_end());
                    }
                }
                Item::Units { category, units } => {
                    let _ = writeln!(out, "  {:<width$}  {units}", format!("{category}:"));
                }
                Item::Key { keys, action } => {
                    let _ = writeln!(out, "  {keys:<width$}  {action}");
                }
            }
        }
    }
    out
}
