use {super::*, std::fmt::NumBuffer};

pub(crate) struct Printer<'a> {
  limit: usize,
  output: String,
  store: &'a Store,
}

impl<'a> Printer<'a> {
  pub(crate) fn finish(self) -> String {
    self.output
  }

  fn is_label(text: &str) -> bool {
    fy_syntax::parse("", &format!("(f {text}: 1)")).is_ok_and(|module| {
      matches!(
        &module.data[0].kind,
        DatumKind::Form(items) if items.len() == 2
          && matches!(
            &items[1].kind,
            DatumKind::Pair { key: Key::Symbol(name), .. } if name == text
          )
      )
    })
  }

  pub(crate) fn new(store: &'a Store, limit: usize) -> Self {
    Self {
      limit,
      output: String::new(),
      store,
    }
  }

  fn pieces(&self, value: Value, quoted: bool, pieces: &mut Vec<Piece>) {
    if let Some(number) = self.store.number(value) {
      pieces.push(Piece::Word(number.to_string()));
      return;
    }

    match value.unpack() {
      Unpacked::Accessor(name) => {
        pieces.push(Piece::Word(format!(".{}", self.store.name(name))));
      }
      Unpacked::Boolean(value) => pieces.push(Piece::Word(value.to_string())),
      Unpacked::EmptyList => pieces.push(Piece::Text("[]")),
      Unpacked::Float(_) | Unpacked::Integer(_) => {
        unreachable!("numbers are displayed first")
      }
      Unpacked::Function(index) => {
        pieces
          .push(Piece::Word(format!("<{}>", self.store.functions[index].0)));
      }
      Unpacked::Nil => pieces.push(Piece::Text("nil")),
      Unpacked::Object(address) => match self.store.heap.get(address) {
        Object::Cell(_)
        | Object::Entry { .. }
        | Object::Integer(_)
        | Object::Node { .. } => {
          unreachable!("internal objects aren't displayed, numbers come first")
        }
        Object::Closure { prototype, .. } => {
          let name = &self.store.prototypes[prototype].name;

          pieces.push(Piece::Word(format!(
            "<{}>",
            if name.is_empty() { "fn" } else { name }
          )));
        }
        Object::Instance { fields, structure } => {
          let structure = &self.store.structures[structure];

          pieces.push(Piece::Word(format!("({}", structure.name)));

          for (index, (value, field)) in
            fields.iter().zip(structure.fields.iter()).enumerate()
          {
            pieces.push(Piece::Text(" "));

            if index >= structure.positional {
              pieces
                .push(Piece::Word(format!("{}: ", self.store.name(*field))));
            }

            pieces.push(Piece::Value {
              quoted: true,
              value: *value,
            });
          }

          pieces.push(Piece::Text(")"));
        }
        Object::Map(_) | Object::Trie { .. } => {
          let entries = self.store.map_entries(value).unwrap();

          pieces.push(Piece::Text("{"));

          for (index, entry) in entries.chunks(2).enumerate() {
            if index > 0 {
              pieces.push(Piece::Text(" "));
            }

            match self.store.string_value(entry[0]) {
              Some(key) if Self::is_label(key) => {
                pieces.push(Piece::Word(key.into()));
              }
              _ => pieces.push(Piece::Value {
                quoted: true,
                value: entry[0],
              }),
            }

            pieces.push(Piece::Text(": "));

            pieces.push(Piece::Value {
              quoted: true,
              value: entry[1],
            });
          }

          pieces.push(Piece::Text("}"));
        }
        Object::Pair { .. } => {
          let (first, rest) = self.store.split(value).unwrap();

          pieces.extend([
            Piece::Text("["),
            Piece::Value {
              quoted: true,
              value: first,
            },
            Piece::Rest(rest),
          ]);
        }
        Object::Place { name, parent } => {
          pieces.push(Piece::Value {
            quoted: true,
            value: parent,
          });

          pieces.push(Piece::Word(format!(".{}", self.store.name(name))));
        }
        Object::String(text) => pieces.push(Piece::Word(if quoted {
          Self::quote(text)
        } else {
          text.into()
        })),
      },
      Unpacked::Slot(name) | Unpacked::Symbol(name) => {
        pieces.push(Piece::Word(self.store.name(name).into()));
      }
      Unpacked::Structure(index) => {
        pieces.push(Piece::Word(self.store.structures[index].name.clone()));
      }
      Unpacked::Undefined => unreachable!("undefined is never a value"),
    }
  }

  pub(crate) fn print(&mut self, value: Value, quoted: bool) -> Result {
    let mut next = Some(Piece::Value { quoted, value });

    let mut pieces = Vec::new();

    while let Some(piece) = next {
      self.store.meter.work(1)?;

      match piece {
        Piece::Rest(list) => match self.store.split(list) {
          None => self.output.push(']'),
          Some((value, rest)) => pieces.extend([
            Piece::Rest(rest),
            Piece::Value {
              quoted: true,
              value,
            },
            Piece::Text(" "),
          ]),
        },
        Piece::Text(text) => self.output.push_str(text),
        Piece::Value { value, .. }
          if let Some(Number::Integer(value)) = self.store.number(value) =>
        {
          self
            .output
            .push_str(value.format_into(&mut NumBuffer::new()));
        }
        Piece::Value {
          quoted: false,
          value,
        } if let Some(text) = self.store.string_value(value) => {
          self.output.push_str(text);
        }
        Piece::Value { quoted, value } => {
          let start = pieces.len();

          self.pieces(value, quoted, &mut pieces);

          pieces[start..].reverse();
        }
        Piece::Word(word) => self.output.push_str(&word),
      }

      ensure! {
        self.output.len() <= self.limit,
        error::OutOfMemory { vm: self.store.id },
      }

      next = pieces.pop();
    }

    Ok(())
  }

  fn quote(text: &str) -> String {
    let mut quoted = String::from("\"");

    for c in text.chars() {
      match c {
        '\n' => quoted.push_str("\\n"),
        '\r' => quoted.push_str("\\r"),
        '\t' => quoted.push_str("\\t"),
        '"' | '\\' | '{' => quoted.extend(['\\', c]),
        _ => quoted.push(c),
      }
    }

    quoted.push('"');

    quoted
  }

  pub(crate) fn reuse(self, output: String) -> Self {
    Self { output, ..self }
  }

  pub(crate) fn text(&mut self, text: &str) {
    self.output.push_str(text);
  }
}
