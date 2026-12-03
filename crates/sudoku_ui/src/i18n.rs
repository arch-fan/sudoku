//! Translations. Add a language by adding a `Lang` variant and a `Strings` table.

use serde::{Deserialize, Serialize};
use sudoku_core::{Dead, Difficulty, Digit, Step, Tactic, Unit};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Lang {
    #[default]
    Es,
    En,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::Es, Lang::En];

    pub fn t(self) -> &'static Strings {
        match self {
            Lang::Es => &ES,
            Lang::En => &EN,
        }
    }

    pub fn native_name(self) -> &'static str {
        match self {
            Lang::Es => "Español",
            Lang::En => "English",
        }
    }

    /// Best guess from a BCP-47 tag such as `es-ES` or `en-US`.
    pub fn from_tag(tag: &str) -> Lang {
        if tag.to_ascii_lowercase().starts_with("en") { Lang::En } else { Lang::Es }
    }

    pub fn difficulty(self, d: Difficulty) -> &'static str {
        let t = self.t();
        match d {
            Difficulty::Easy => t.easy,
            Difficulty::Medium => t.medium,
            Difficulty::Hard => t.hard,
            Difficulty::Expert => t.expert,
            Difficulty::Extreme => t.extreme,
        }
    }

    pub fn difficulty_blurb(self, d: Difficulty) -> &'static str {
        let t = self.t();
        match d {
            Difficulty::Easy => t.easy_blurb,
            Difficulty::Medium => t.medium_blurb,
            Difficulty::Hard => t.hard_blurb,
            Difficulty::Expert => t.expert_blurb,
            Difficulty::Extreme => t.extreme_blurb,
        }
    }

    /// "la fila 3" / "row 3".
    fn unit(self, u: Unit) -> String {
        match (self, u) {
            (Lang::Es, Unit::Row(r)) => format!("la fila {}", r + 1),
            (Lang::Es, Unit::Col(c)) => format!("la columna {}", c + 1),
            (Lang::Es, Unit::Box(b)) => format!("el bloque {}", b + 1),
            (Lang::En, Unit::Row(r)) => format!("row {}", r + 1),
            (Lang::En, Unit::Col(c)) => format!("column {}", c + 1),
            (Lang::En, Unit::Box(b)) => format!("box {}", b + 1),
        }
    }

    /// "de la fila 3" / "del bloque 2" / "in row 3".
    fn of_unit(self, u: Unit) -> String {
        match (self, u) {
            (Lang::Es, Unit::Box(b)) => format!("del bloque {}", b + 1),
            (Lang::Es, u) => format!("de {}", self.unit(u)),
            (Lang::En, u) => format!("in {}", self.unit(u)),
        }
    }

    fn list(self, digits: impl Iterator<Item = Digit>) -> String {
        let v: Vec<String> = digits.map(|d| d.to_string()).collect();
        match v.len() {
            0 => String::new(),
            1 => v[0].clone(),
            n => {
                let and = if self == Lang::Es { "y" } else { "and" };
                format!("{} {and} {}", v[..n - 1].join(", "), v[n - 1])
            }
        }
    }

    fn unit_no(u: Unit) -> u8 {
        match u {
            Unit::Row(n) | Unit::Col(n) | Unit::Box(n) => n + 1,
        }
    }

    /// "las filas 2 y 7" / "rows 2 and 7" (all units of the same kind).
    fn units(self, us: &[Unit]) -> String {
        let nums = self.list(us.iter().map(|&u| Self::unit_no(u)));
        let es = self == Lang::Es;
        let kind = match us.first() {
            Some(Unit::Row(_)) => if es { "filas" } else { "rows" },
            Some(Unit::Col(_)) => if es { "columnas" } else { "columns" },
            _ => if es { "bloques" } else { "boxes" },
        };
        if es { format!("las {kind} {nums}") } else { format!("{kind} {nums}") }
    }

    /// "pareja" / "pair" for a subset of `size` cells.
    fn subset(self, size: u8) -> &'static str {
        match (self, size) {
            (Lang::Es, 2) => "pareja",
            (Lang::Es, 3) => "trío",
            (Lang::Es, _) => "cuarteto",
            (Lang::En, 2) => "pair",
            (Lang::En, 3) => "triple",
            (Lang::En, _) => "quad",
        }
    }

    pub fn tactic_title(self, s: &Step) -> String {
        let es = self == Lang::Es;
        let pick = |a: &str, b: &str| if es { a.to_string() } else { b.to_string() };
        match &s.tactic {
            Tactic::Mistake { .. } => pick("Hay un error", "There's a mistake"),
            Tactic::BadNotes { .. } => pick("Notas incorrectas", "Wrong notes"),
            Tactic::FullHouse { .. } => pick("Última casilla", "Last cell"),
            Tactic::HiddenSingle { .. } => pick("Único lugar", "Only spot"),
            Tactic::NakedSingle { .. } => pick("Único candidato", "Single candidate"),
            Tactic::Pointing { .. } => pick("Bloqueo en bloque", "Pointing"),
            Tactic::Claiming { .. } => pick("Bloqueo en línea", "Claiming"),
            Tactic::NakedSubset { size, .. } => {
                if es {
                    let s = self.subset(*size);
                    let adj = if *size == 2 { "desnuda" } else { "desnudo" };
                    format!("{} {adj}", cap(s))
                } else {
                    format!("Naked {}", self.subset(*size))
                }
            }
            Tactic::HiddenSubset { size, .. } => {
                if es {
                    let s = self.subset(*size);
                    let adj = if *size == 2 { "oculta" } else { "oculto" };
                    format!("{} {adj}", cap(s))
                } else {
                    format!("Hidden {}", self.subset(*size))
                }
            }
            Tactic::Fish { base, .. } => match base.len() {
                2 => "X-Wing".into(),
                3 => "Swordfish".into(),
                _ => "Jellyfish".into(),
            },
            Tactic::Skyscraper { .. } => pick("Rascacielos", "Skyscraper"),
            Tactic::TwoStringKite { .. } => pick("Cometa", "2-String Kite"),
            Tactic::YWing { .. } => "Y-Wing".into(),
            Tactic::XyzWing { .. } => "XYZ-Wing".into(),
            Tactic::UniqueRectangle { .. } => pick("Rectángulo único", "Unique rectangle"),
            Tactic::SimpleColoring { .. } => pick("Coloreado", "Simple coloring"),
            Tactic::XyChain { .. } => pick("Cadena XY", "XY-Chain"),
            Tactic::Contradiction { .. } => pick("Descarte", "Contradiction"),
            Tactic::Reveal { .. } => pick("Paso muy difícil", "Very tough spot"),
        }
    }

    pub fn tactic_level(self, s: &Step) -> &'static str {
        if matches!(s.tactic, Tactic::Mistake { .. } | Tactic::BadNotes { .. }) {
            return if self == Lang::Es { "Revisión" } else { "Check" };
        }
        let ix = s.tactic.level().min(4) as usize;
        match self {
            Lang::Es => ["Básica", "Intermedia", "Avanzada", "Experta", "Último recurso"][ix],
            Lang::En => ["Basic", "Intermediate", "Advanced", "Expert", "Last resort"][ix],
        }
    }

    /// Label of the button that applies the step.
    pub fn tactic_apply(self, s: &Step) -> String {
        let es = self == Lang::Es;
        match s.tactic {
            Tactic::Mistake { .. } => self.t().erase_it.into(),
            Tactic::BadNotes { .. } => if es { "Corregir notas".into() } else { "Fix notes".into() },
            _ => match s.place {
                Some((_, d)) => self.place_digit(d),
                None => {
                    let n = s.eliminate.len();
                    match (es, n) {
                        (true, 1) => "Quitar candidato".into(),
                        (true, _) => format!("Quitar {n} candidatos"),
                        (false, 1) => "Remove candidate".into(),
                        (false, _) => format!("Remove {n} candidates"),
                    }
                }
            },
        }
    }

    /// The three stages of a tactic: the idea → where it is here → what it gives.
    pub fn tactic_text(self, s: &Step, stage: usize) -> String {
        let [idea, here, result] = if self == Lang::Es { self.tactic_es(s) } else { self.tactic_en(s) };
        match stage {
            0 => idea,
            1 => here,
            _ => result,
        }
    }

    fn placed(s: &Step) -> Digit {
        s.place.map_or(0, |(_, d)| d)
    }

    fn tactic_es(self, s: &Step) -> [String; 3] {
        let d = Self::placed(s);
        match &s.tactic {
            Tactic::Mistake { wrong, .. } => [
                "Antes de buscar técnicas, revisa la casilla marcada: el número que has puesto no es correcto.".into(),
                if s.blockers.is_empty() {
                    format!("El {wrong} no choca a simple vista con nada, pero no lleva a la solución.")
                } else {
                    format!("Ese {wrong} choca con otro {wrong} de su fila, columna o bloque.")
                },
                "Bórralo y vuelve a pensar qué número encaja.".into(),
            ],
            Tactic::BadNotes { fixed, .. } => [
                "Las técnicas trabajan con tus notas, así que antes hay que revisarlas.".into(),
                "Las notas de la casilla marcada descartan el número que de verdad va ahí. Alguna eliminación fue un error.".into(),
                format!("Vamos a rehacer sus candidatos con lo que permite el tablero: {}.", self.list(fixed.iter())),
            ],
            Tactic::FullHouse { unit } => [
                "Cada fila, columna y bloque lleva del 1 al 9 sin repetir. Si solo le falta un número, el hueco que queda es suyo.".into(),
                format!("Mira {}: solo le queda una casilla libre.", self.unit(*unit)),
                format!("El único número que falta es el {d}, así que va en esa casilla."),
            ],
            Tactic::HiddenSingle { unit, via_notes } => [
                "Elige un número y una fila, columna o bloque. Si ese número solo cabe en una casilla, tiene que ir ahí aunque la casilla admita otros.".into(),
                format!(
                    "Busca dónde puede ir el {d} {}. Los {d} resaltados ya ocupan esas filas, columnas o bloques{}.",
                    self.of_unit(*unit),
                    if *via_notes { ", y tus notas descartan el resto" } else { "" }
                ),
                format!("Solo queda un sitio para el {d} {}: la casilla marcada.", self.of_unit(*unit)),
            ],
            Tactic::NakedSingle { seen, via_notes } => [
                "Mira todo lo que ve una casilla: su fila, su columna y su bloque. Si ya aparecen ocho números distintos, solo queda uno.".into(),
                if *via_notes {
                    format!("Ahí ya aparecen {}, y tus notas descartan el resto.", self.list(seen.iter()))
                } else {
                    format!("Ahí ya aparecen {}.", self.list(seen.iter()))
                },
                format!("El único número posible es el {d}."),
            ],
            Tactic::Pointing { digit, boxu, line } => [
                "Si dentro de un bloque un número solo puede ir en una misma fila o columna, en esa línea no puede ir en ningún otro bloque.".into(),
                format!("En {}, el {digit} solo cabe en las casillas marcadas, y todas están en {}.", self.unit(*boxu), self.unit(*line)),
                format!("El {digit} {} estará dentro {}. Quítalo de las demás casillas de esa línea.", self.of_unit(*line), self.of_unit(*boxu)),
            ],
            Tactic::Claiming { digit, line, boxu } => [
                "Si en una fila o columna un número solo cabe dentro de un bloque, en ese bloque tiene que estar en esa línea.".into(),
                format!("En {}, el {digit} solo cabe en las casillas marcadas, todas dentro {}.", self.unit(*line), self.of_unit(*boxu)),
                format!("El {digit} {} tiene que estar en {}. Quítalo del resto del bloque.", self.of_unit(*boxu), self.unit(*line)),
            ],
            Tactic::NakedSubset { unit, digits, size } => [
                format!(
                    "Si {size} casillas de una unidad solo pueden contener los mismos {size} números, esos números son suyos: ninguna otra casilla de la unidad puede tenerlos."
                ),
                format!("En {}, las {size} casillas marcadas solo pueden ser {}.", self.unit(*unit), self.list(digits.iter())),
                format!("{} se reparten entre ellas, así que quítalos de las demás casillas {}.", cap(&self.list(digits.iter())), self.of_unit(*unit)),
            ],
            Tactic::HiddenSubset { unit, digits, size } => [
                format!(
                    "Si {size} números solo caben en las mismas {size} casillas de una unidad, esas casillas les pertenecen: cualquier otro candidato en ellas sobra."
                ),
                format!("En {}, los números {} solo caben en las {size} casillas marcadas.", self.unit(*unit), self.list(digits.iter())),
                format!("Esas casillas son para {}: borra el resto de sus candidatos.", self.list(digits.iter())),
            ],
            Tactic::Fish { digit, base, cover } => {
                let n = base.len();
                [
                    format!(
                        "Si en {n} filas un número solo cabe dentro de las mismas {n} columnas (o al revés), cada fila pone su número en una columna distinta: esas columnas quedan cubiertas."
                    ),
                    format!("Mira el {digit} en {}: solo cabe en {}.", self.units(base), self.units(cover)),
                    format!("Los {n} {digit} de {} ocupan {}, así que el {digit} sale del resto de esas líneas.", self.units(base), self.units(cover)),
                ]
            }
            Tactic::Skyscraper { digit, lines, base } => [
                "Dos líneas donde un número solo tiene 2 sitios, con un extremo de cada una alineado. Como solo uno de los alineados puede llevarlo, una de las dos «cimas» lo lleva.".into(),
                format!(
                    "En {} el {digit} solo tiene dos sitios. Los dos de {} no pueden ser {digit} a la vez.",
                    self.units(lines),
                    self.unit(*base)
                ),
                format!("Así que al menos una cima (en verde) es {digit}: quítalo de las casillas que ven a las dos."),
            ],
            Tactic::TwoStringKite { digit, row, col, boxu } => [
                "Una fila y una columna donde un número solo tiene 2 sitios, unidas dentro de un bloque. Uno de los dos extremos libres tiene que llevarlo.".into(),
                format!(
                    "En {} y {} el {digit} solo tiene dos sitios, y dos de ellos comparten {}: solo uno puede ser {digit}.",
                    self.unit(*row),
                    self.unit(*col),
                    self.unit(*boxu)
                ),
                format!("Por tanto, uno de los extremos libres (en verde) es {digit}: las casillas que ven a ambos no pueden serlo."),
            ],
            Tactic::YWing { x, y, z } => [
                "Una casilla «pivote» con 2 candidatos ve a dos «pinzas» que comparten un tercer número. Sea cual sea el pivote, una de las pinzas tendrá ese número.".into(),
                format!("El pivote es {x} o {y}. Si es {x}, la pinza {x}/{z} será {z}; si es {y}, la pinza {y}/{z} será {z}."),
                format!("En los dos casos una pinza es {z}: ninguna casilla que vea a ambas puede ser {z}."),
            ],
            Tactic::XyzWing { x, y, z } => [
                "Como el Y-Wing, pero el pivote tiene 3 candidatos. Entre el pivote y las dos pinzas, alguno tendrá el número común.".into(),
                format!("El pivote es {x}, {y} o {z}; las pinzas son {x}/{z} y {y}/{z}. Si el pivote no es {z}, una pinza lo será."),
                format!("El {z} está en el pivote o en una pinza: quítalo de las casillas que ven a las tres."),
            ],
            Tactic::UniqueRectangle { digits } => [
                "Un sudoku bien hecho tiene una sola solución. Si 4 casillas en 2 filas, 2 columnas y 2 bloques solo pudieran ser los mismos 2 números, se podrían intercambiar y habría dos soluciones.".into(),
                format!("Tres esquinas del rectángulo solo pueden ser {}. La cuarta tiene más opciones.", self.list(digits.iter())),
                format!("Para no caer en ese patrón imposible, la cuarta esquina no puede ser {}.", self.list(digits.iter()).replace(" y ", " ni ")),
            ],
            Tactic::SimpleColoring { digit, wrap } => [
                "Une las casillas donde un número solo tiene 2 sitios en una unidad, alternando dos colores. Uno de los colores lleva el número en todas sus casillas y el otro en ninguna.".into(),
                if *wrap {
                    format!("Sigue la cadena del {digit}: dos casillas del mismo color se ven entre sí, y no pueden ser {digit} las dos.")
                } else {
                    format!("Sigue la cadena del {digit}: o todas las azules son {digit}, o todas las verdes.")
                },
                if *wrap {
                    format!("Ese color es falso: quita el {digit} de todas sus casillas.")
                } else {
                    format!("Las casillas que ven un azul y un verde nunca pueden ser {digit}.")
                },
            ],
            Tactic::XyChain { z, length } => [
                "Una cadena de casillas con 2 candidatos, cada una unida a la siguiente por un número. Si la primera no tiene cierto número, la cadena obliga a que la última sí.".into(),
                format!("Si la primera casilla no es {z}, es su otro número (azul); eso fuerza cada una de las {length} casillas hasta la última, que sería {z}."),
                format!("Uno de los dos extremos es {z}: quítalo de las casillas que ven a ambos."),
            ],
            Tactic::Contradiction { digit, chain, dead, deep, .. } => {
                let n = chain.len();
                let how = if *deep { "únicos y bloqueos" } else { "únicos" };
                let dead = match dead {
                    Dead::Cell(_) => "la casilla en rojo se queda sin ningún candidato".to_string(),
                    Dead::Digit(u, x) => format!("el {x} ya no cabe en ningún sitio {}", self.of_unit(*u)),
                };
                [
                    "Cuando ninguna técnica funciona, prueba un candidato y sigue sus consecuencias. Si llevan a algo imposible, ese candidato se descarta.".into(),
                    match n {
                        0 => format!("Supón que la casilla marcada es un {digit}. Solo con eso ya se rompe el tablero."),
                        1 => format!("Supón que la casilla marcada es un {digit}. Eso obliga a colocar otro número (en verde) con {how}."),
                        _ => format!("Supón que la casilla marcada es un {digit}. Eso obliga a colocar {n} números más (en verde) con {how}."),
                    },
                    format!("Al final {dead}: ¡contradicción! El {digit} no puede ir ahí."),
                ]
            }
            Tactic::Reveal { candidates } => [
                "Este paso necesita varias suposiciones encadenadas, más de lo que se explica bien en un paso.".into(),
                format!("La casilla más restringida puede ser {}.", self.list(candidates.iter())),
                format!("Siguiendo todas las ramas, solo el {d} lleva a la solución."),
            ],
        }
    }

    fn tactic_en(self, s: &Step) -> [String; 3] {
        let d = Self::placed(s);
        match &s.tactic {
            Tactic::Mistake { wrong, .. } => [
                "Before looking for techniques, check the highlighted cell: the number you entered is not correct.".into(),
                if s.blockers.is_empty() {
                    format!("The {wrong} doesn't clash with anything yet, but it doesn't lead to the solution.")
                } else {
                    format!("That {wrong} clashes with another {wrong} in its row, column or box.")
                },
                "Erase it and think again about which number fits.".into(),
            ],
            Tactic::BadNotes { fixed, .. } => [
                "Techniques work on your notes, so those need checking first.".into(),
                "The notes in the highlighted cell rule out the number that actually belongs there. One elimination was a slip.".into(),
                format!("Let's rebuild its candidates from what the board allows: {}.", self.list(fixed.iter())),
            ],
            Tactic::FullHouse { unit } => [
                "Every row, column and box holds 1 to 9 exactly once. If just one number is missing, the last gap is its.".into(),
                format!("Look at {}: it has a single empty cell left.", self.unit(*unit)),
                format!("The only missing number is {d}, so it goes in that cell."),
            ],
            Tactic::HiddenSingle { unit, via_notes } => [
                "Pick a number and a row, column or box. If that number fits in only one cell, it must go there, even if the cell allows others.".into(),
                format!(
                    "Find where the {d} can go {}. The highlighted {d}s already cover those rows, columns or boxes{}.",
                    self.of_unit(*unit),
                    if *via_notes { ", and your notes rule out the rest" } else { "" }
                ),
                format!("There's a single spot left for the {d} {}: the highlighted cell.", self.of_unit(*unit)),
            ],
            Tactic::NakedSingle { seen, via_notes } => [
                "Look at everything a cell sees: its row, column and box. If eight different numbers already appear, only one is left.".into(),
                if *via_notes {
                    format!("You can already see {} there, and your notes rule out the rest.", self.list(seen.iter()))
                } else {
                    format!("You can already see {} there.", self.list(seen.iter()))
                },
                format!("The only possible number is {d}."),
            ],
            Tactic::Pointing { digit, boxu, line } => [
                "If inside a box a number can only go in one row or column, it can't go anywhere else on that line.".into(),
                format!("In {}, the {digit} only fits in the highlighted cells, all of them in {}.", self.unit(*boxu), self.unit(*line)),
                format!("The {digit} of {} will be inside {}. Remove it from the rest of that line.", self.unit(*line), self.unit(*boxu)),
            ],
            Tactic::Claiming { digit, line, boxu } => [
                "If in a row or column a number only fits inside one box, then in that box it must be on that line.".into(),
                format!("In {}, the {digit} only fits in the highlighted cells, all inside {}.", self.unit(*line), self.unit(*boxu)),
                format!("The {digit} of {} must be on {}. Remove it from the rest of the box.", self.unit(*boxu), self.unit(*line)),
            ],
            Tactic::NakedSubset { unit, digits, size } => [
                format!(
                    "If {size} cells of a unit can only hold the same {size} numbers, those numbers belong to them: no other cell of the unit can have them."
                ),
                format!("In {}, the {size} highlighted cells can only be {}.", self.unit(*unit), self.list(digits.iter())),
                format!("{} are shared among them, so remove them from the other cells of {}.", self.list(digits.iter()), self.unit(*unit)),
            ],
            Tactic::HiddenSubset { unit, digits, size } => [
                format!(
                    "If {size} numbers fit only in the same {size} cells of a unit, those cells belong to them: any other candidate there is extra."
                ),
                format!("In {}, the numbers {} only fit in the {size} highlighted cells.", self.unit(*unit), self.list(digits.iter())),
                format!("Those cells are for {}: erase their other candidates.", self.list(digits.iter())),
            ],
            Tactic::Fish { digit, base, cover } => {
                let n = base.len();
                [
                    format!(
                        "If in {n} rows a number only fits within the same {n} columns (or the other way round), each row puts it in a different column: those columns are covered."
                    ),
                    format!("Look at the {digit} in {}: it only fits in {}.", self.units(base), self.units(cover)),
                    format!("The {n} {digit}s of {} take {}, so the {digit} leaves the rest of those lines.", self.units(base), self.units(cover)),
                ]
            }
            Tactic::Skyscraper { digit, lines, base } => [
                "Two lines where a number has only 2 spots, with one end of each aligned. Only one aligned end can hold it, so one of the two \"tops\" does.".into(),
                format!(
                    "In {} the {digit} has just two spots. The two in {} can't both be {digit}.",
                    self.units(lines),
                    self.unit(*base)
                ),
                format!("So at least one top (green) is {digit}: remove it from cells that see both."),
            ],
            Tactic::TwoStringKite { digit, row, col, boxu } => [
                "A row and a column where a number has only 2 spots, joined inside a box. One of the two free ends must hold it.".into(),
                format!(
                    "In {} and {} the {digit} has two spots each, and two of them share {}: only one can be {digit}.",
                    self.unit(*row),
                    self.unit(*col),
                    self.unit(*boxu)
                ),
                format!("So one free end (green) is {digit}: cells that see both can't be."),
            ],
            Tactic::YWing { x, y, z } => [
                "A two-candidate \"pivot\" sees two \"pincers\" that share a third number. Whatever the pivot is, one pincer gets that number.".into(),
                format!("The pivot is {x} or {y}. If {x}, the {x}/{z} pincer becomes {z}; if {y}, the {y}/{z} pincer becomes {z}."),
                format!("Either way a pincer is {z}: no cell that sees both can be {z}."),
            ],
            Tactic::XyzWing { x, y, z } => [
                "Like a Y-Wing, but the pivot has 3 candidates. Between the pivot and both pincers, one holds the shared number.".into(),
                format!("The pivot is {x}, {y} or {z}; the pincers are {x}/{z} and {y}/{z}. If the pivot isn't {z}, a pincer is."),
                format!("The {z} is in the pivot or a pincer: remove it from cells that see all three."),
            ],
            Tactic::UniqueRectangle { digits } => [
                "A proper sudoku has one solution. If 4 cells over 2 rows, 2 columns and 2 boxes could only be the same 2 numbers, they could swap and there'd be two solutions.".into(),
                format!("Three corners of the rectangle can only be {}. The fourth has more options.", self.list(digits.iter())),
                format!("To avoid that impossible pattern, the fourth corner can't be {}.", self.list(digits.iter()).replace(" and ", " or ")),
            ],
            Tactic::SimpleColoring { digit, wrap } => [
                "Link the cells where a number has just 2 spots in a unit, alternating two colours. One colour holds the number in all its cells, the other in none.".into(),
                if *wrap {
                    format!("Follow the chain of {digit}: two cells of the same colour see each other, and they can't both be {digit}.")
                } else {
                    format!("Follow the chain of {digit}: either all blue cells are {digit}, or all green ones.")
                },
                if *wrap {
                    format!("That colour is false: remove the {digit} from all its cells.")
                } else {
                    format!("Cells that see one blue and one green can never be {digit}.")
                },
            ],
            Tactic::XyChain { z, length } => [
                "A chain of two-candidate cells, each linked to the next by a number. If the first lacks a certain number, the chain forces the last to have it.".into(),
                format!("If the first cell isn't {z}, it's its other number (blue); that forces each of the {length} cells down to the last, which would be {z}."),
                format!("One of the two ends is {z}: remove it from cells that see both."),
            ],
            Tactic::Contradiction { digit, chain, dead, deep, .. } => {
                let n = chain.len();
                let how = if *deep { "singles and locked candidates" } else { "singles" };
                let dead = match dead {
                    Dead::Cell(_) => "the red cell is left with no candidates".to_string(),
                    Dead::Digit(u, x) => format!("the {x} has nowhere left to go {}", self.of_unit(*u)),
                };
                [
                    "When no technique works, try a candidate and follow what it forces. If that leads somewhere impossible, the candidate is ruled out.".into(),
                    match n {
                        0 => format!("Suppose the highlighted cell is a {digit}. That alone breaks the board."),
                        1 => format!("Suppose the highlighted cell is a {digit}. That forces one more number (green) using {how}."),
                        _ => format!("Suppose the highlighted cell is a {digit}. That forces {n} more numbers (green) using {how}."),
                    },
                    format!("In the end {dead}: contradiction! The {digit} can't go there."),
                ]
            }
            Tactic::Reveal { candidates } => [
                "This step needs several nested guesses, more than one step can explain well.".into(),
                format!("The most constrained cell can be {}.", self.list(candidates.iter())),
                format!("Following every branch, only {d} leads to the solution."),
            ],
        }
    }

    /// Escalating cheer for streak milestones.
    pub fn streak_word(self, streak: u32) -> &'static str {
        let ix = match streak {
            0..=3 => 0,
            4..=5 => 1,
            6..=11 => 2,
            12..=19 => 3,
            _ => 4,
        };
        match self {
            Lang::Es => ["¡Bien!", "¡Genial!", "¡Increíble!", "¡Imparable!", "¡Leyenda!"][ix],
            Lang::En => ["Nice!", "Great!", "Amazing!", "Unstoppable!", "Legendary!"][ix],
        }
    }

    pub fn streak_label(self, streak: u32) -> String {
        match self {
            Lang::Es => format!("{streak} seguidas"),
            Lang::En => format!("{streak} in a row"),
        }
    }

    pub fn place_digit(self, d: Digit) -> String {
        match self {
            Lang::Es => format!("Colocar {d}"),
            Lang::En => format!("Place {d}"),
        }
    }

    pub fn step_of(self, step: usize, total: usize) -> String {
        match self {
            Lang::Es => format!("Paso {} de {}", step + 1, total),
            Lang::En => format!("Step {} of {}", step + 1, total),
        }
    }
}

pub struct Strings {
    pub tagline: &'static str,
    pub play: &'static str,
    pub continue_game: &'static str,
    pub choose_difficulty: &'static str,
    pub tab_play: &'static str,
    pub tab_records: &'static str,
    pub tab_settings: &'static str,
    pub easy: &'static str,
    pub medium: &'static str,
    pub hard: &'static str,
    pub expert: &'static str,
    pub extreme: &'static str,
    pub easy_blurb: &'static str,
    pub medium_blurb: &'static str,
    pub hard_blurb: &'static str,
    pub expert_blurb: &'static str,
    pub extreme_blurb: &'static str,
    pub best: &'static str,
    pub combo: &'static str,
    pub difficulty: &'static str,
    pub mistakes: &'static str,
    pub time: &'static str,
    pub undo: &'static str,
    pub erase: &'static str,
    pub notes: &'static str,
    pub tactic: &'static str,
    pub paused: &'static str,
    pub excellent: &'static str,
    pub solved: &'static str,
    pub score: &'static str,
    pub new_game: &'static str,
    pub home: &'static str,
    pub game_over: &'static str,
    pub game_over_body: &'static str,
    pub game_over_final_body: &'static str,
    pub second_chance: &'static str,
    pub new_record: &'static str,
    pub records_title: &'static str,
    pub played: &'static str,
    pub won: &'static str,
    pub win_rate: &'static str,
    pub best_time: &'static str,
    pub avg_time: &'static str,
    pub best_score: &'static str,
    pub top_games: &'static str,
    pub no_records: &'static str,
    pub wins: &'static str,
    pub streak: &'static str,
    pub settings_title: &'static str,
    pub language: &'static str,
    pub theme: &'static str,
    pub gameplay: &'static str,
    pub mistake_limit: &'static str,
    pub mistake_limit_sub: &'static str,
    pub show_timer: &'static str,
    pub show_timer_sub: &'static str,
    pub highlight_same: &'static str,
    pub highlight_same_sub: &'static str,
    pub haptics: &'static str,
    pub haptics_sub: &'static str,
    pub keep_awake: &'static str,
    pub keep_awake_sub: &'static str,
    pub data: &'static str,
    pub reset_stats: &'static str,
    pub reset_confirm: &'static str,
    pub saved_locally: &'static str,
    pub next: &'static str,
    pub back: &'static str,
    pub erase_it: &'static str,
}

pub static ES: Strings = Strings {
    tagline: "Entrena la mente, un número a la vez",
    play: "Jugar",
    continue_game: "Continuar",
    choose_difficulty: "Elige la dificultad",
    tab_play: "Jugar",
    tab_records: "Récords",
    tab_settings: "Ajustes",
    easy: "Fácil",
    medium: "Medio",
    hard: "Difícil",
    expert: "Experto",
    extreme: "Extremo",
    easy_blurb: "Para calentar",
    medium_blurb: "Relajado pero con miga",
    hard_blurb: "Candidatos bloqueados y parejas",
    expert_blurb: "X-Wing, alas y cadenas",
    extreme_blurb: "Descarte: solo para valientes",
    best: "Mejor",
    combo: "Combo",
    difficulty: "Dificultad",
    mistakes: "Errores",
    time: "Tiempo",
    undo: "Deshacer",
    erase: "Borrar",
    notes: "Notas",
    tactic: "Táctica",
    paused: "Pausado",
    excellent: "¡Excelente!",
    solved: "Sudoku completado",
    score: "Puntuación",
    new_game: "Nueva partida",
    home: "Inicio",
    game_over: "Fin de la partida",
    game_over_body: "Has cometido 3 errores. ¿Quieres seguir con una última oportunidad?",
    game_over_final_body: "Has vuelto a fallar y ya gastaste la segunda oportunidad.",
    second_chance: "Segunda oportunidad",
    new_record: "¡Nuevo récord!",
    records_title: "Récords",
    played: "Jugadas",
    won: "Ganadas",
    win_rate: "Victorias",
    best_time: "Mejor tiempo",
    avg_time: "Tiempo medio",
    best_score: "Mejor puntuación",
    top_games: "Mejores partidas",
    no_records: "Aún no hay partidas ganadas en este nivel. ¡A por la primera!",
    wins: "Ganadas",
    streak: "Racha",
    settings_title: "Ajustes",
    language: "Idioma",
    theme: "Tema",
    gameplay: "Juego",
    mistake_limit: "Límite de errores",
    mistake_limit_sub: "La partida termina al tercer error",
    show_timer: "Mostrar tiempo",
    show_timer_sub: "Cronómetro durante la partida",
    highlight_same: "Resaltar iguales",
    highlight_same_sub: "Marca los números iguales al seleccionado",
    haptics: "Vibración",
    haptics_sub: "Respuesta táctil al jugar",
    keep_awake: "Pantalla siempre encendida",
    keep_awake_sub: "No se apaga mientras juegas",
    data: "Datos",
    reset_stats: "Borrar estadísticas",
    reset_confirm: "Toca otra vez para confirmar",
    saved_locally: "Todo se guarda en este dispositivo, sin servidores.",
    next: "Siguiente",
    back: "Atrás",
    erase_it: "Borrar número",
};

pub static EN: Strings = Strings {
    tagline: "Train your brain, one number at a time",
    play: "Play",
    continue_game: "Continue",
    choose_difficulty: "Choose difficulty",
    tab_play: "Play",
    tab_records: "Records",
    tab_settings: "Settings",
    easy: "Easy",
    medium: "Medium",
    hard: "Hard",
    expert: "Expert",
    extreme: "Extreme",
    easy_blurb: "A gentle warm-up",
    medium_blurb: "Relaxed with a bite",
    hard_blurb: "Locked candidates and pairs",
    expert_blurb: "X-Wing, wings and chains",
    extreme_blurb: "Trial and error: only for the brave",
    best: "Best",
    combo: "Combo",
    difficulty: "Difficulty",
    mistakes: "Mistakes",
    time: "Time",
    undo: "Undo",
    erase: "Erase",
    notes: "Notes",
    tactic: "Tactic",
    paused: "Paused",
    excellent: "Excellent!",
    solved: "Sudoku solved",
    score: "Score",
    new_game: "New game",
    home: "Home",
    game_over: "Game over",
    game_over_body: "You made 3 mistakes. Keep going with one last chance?",
    game_over_final_body: "Another mistake, and the second chance is already spent.",
    second_chance: "Second chance",
    new_record: "New record!",
    records_title: "Records",
    played: "Played",
    won: "Won",
    win_rate: "Win rate",
    best_time: "Best time",
    avg_time: "Average time",
    best_score: "Best score",
    top_games: "Top games",
    no_records: "No wins at this level yet. Go get the first one!",
    wins: "Wins",
    streak: "Streak",
    settings_title: "Settings",
    language: "Language",
    theme: "Theme",
    gameplay: "Gameplay",
    mistake_limit: "Mistake limit",
    mistake_limit_sub: "The game ends on the third mistake",
    show_timer: "Show timer",
    show_timer_sub: "Stopwatch while playing",
    highlight_same: "Highlight matches",
    highlight_same_sub: "Mark numbers equal to the selected one",
    haptics: "Haptics",
    haptics_sub: "Vibrate on moves",
    keep_awake: "Keep screen on",
    keep_awake_sub: "The screen stays on while you play",
    data: "Data",
    reset_stats: "Reset statistics",
    reset_confirm: "Tap again to confirm",
    saved_locally: "Everything is stored on this device, no servers.",
    next: "Next",
    back: "Back",
    erase_it: "Erase number",
};

/// "pareja" → "Pareja".
fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}
