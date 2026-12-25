use super::*;

impl Vm {
  pub(crate) fn install(
    &mut self,
    origin: &Origin,
    program: &Program,
  ) -> Result {
    let previous =
      mem::replace(self.namespace_of(origin)?, program.namespace.clone());

    let changed = previous
      .bindings
      .iter()
      .filter(|(name, binding)| {
        program.namespace.bindings.get(name) != Some(binding)
      })
      .filter_map(|(_, binding)| match binding {
        Binding::Macro(transformer) => Some(transformer.clone()),
        Binding::Global { .. }
        | Binding::Host
        | Binding::Module(_)
        | Binding::Structure(_) => None,
      })
      .collect::<Vec<Rc<Transformer>>>();

    let programs = match self.reexpand(&changed, &program.defined) {
      Err(error) => {
        *self.namespace_of(origin)? = previous;
        return Err(error);
      }
      Ok(programs) => programs,
    };

    for program in programs {
      self.remember(&program);
      self.execute(program.prototype, &[])?;
      self.store.roots.pop();
    }

    self.remember(program);

    Ok(())
  }

  fn is_current(
    &mut self,
    script: &Rc<Script>,
    definition: &Definition,
  ) -> bool {
    let index = definition.index;

    let is_bound = self.namespace_of(&script.origin).is_ok_and(|namespace| {
      matches!(
        namespace.bindings.get(&definition.name),
        Some(Binding::Global { index: bound, .. }) if *bound == index
      )
    });

    is_bound
      && matches!(
        self.store.globals[index].unpack(),
        Unpacked::Object(address) if matches!(
          self.store.heap.get(address),
          Object::Closure { prototype, .. }
            if Rc::ptr_eq(&self.store.prototypes[prototype].script, script)
        )
      )
  }

  fn reexpand(
    &mut self,
    changed: &[Rc<Transformer>],
    defined: &BTreeSet<GlobalId>,
  ) -> Result<Vec<Program>> {
    let users = self
      .definitions
      .iter()
      .filter(|(index, (_, definition))| {
        !defined.contains(index)
          && definition
            .transformers
            .iter()
            .any(|transformer| changed.contains(transformer))
      })
      .map(|(_, user)| user.clone())
      .collect::<Vec<(Rc<Script>, Definition)>>();

    let mut programs = Vec::new();

    for (script, definition) in users {
      if !self.is_current(&script, &definition) {
        continue;
      }

      let namespace = self.namespace_of(&script.origin)?.clone();

      let module = Module {
        comments: Vec::new(),
        data: vec![definition.datum],
      };

      programs.push(self.compile_module(&script, &module, namespace, &[])?);
    }

    Ok(programs)
  }

  pub(crate) fn remember(&mut self, program: &Program) {
    let script = self.store.prototypes[program.prototype].script.clone();

    self
      .definitions
      .extend(program.definitions.iter().map(|definition| {
        (definition.index, (script.clone(), definition.clone()))
      }));
  }
}

#[cfg(all(test, not(miri)))]
mod tests {
  use {super::*, pretty_assertions::assert_eq};

  #[test]
  fn reexpansion() {
    #[track_caller]
    fn case(sources: &[&str], expected: &str) {
      let mut vm = Vm::stress();

      vm.loader(|_| {
        Ok(
          "(macro (m a) [a]) (macro (n a) (m a)) (define (f) (m 1)) (export f m n)"
            .into(),
        )
      });

      let actual = vm.scope(|scope| {
        let (last, sources) = sources.split_last().unwrap();

        for source in sources {
          let (context, source) = match source.strip_prefix("m: ") {
            None => (Context::Main, *source),
            Some(source) => (Context::Module("m"), source),
          };

          scope.evaluate(context, "foo", source).unwrap();
        }

        match scope.run("bar", last) {
          Err(error) => error.to_string(),
          Ok(value) => scope.display(value),
        }
      });

      assert_eq!(actual, expected, "{sources:?}");
    }

    case(
      &["(macro (m) 1) (define (f) (m))", "(macro (m) 2)", "(f)"],
      "2",
    );
    case(
      &[
        "(macro (m) 1) (define (f) (m))",
        "(macro (m) 2)",
        "(macro (m) 3)",
        "(f)",
      ],
      "3",
    );
    case(
      &["(macro (m) 1) (define f (fn () (m)))", "(macro (m) 2) (f)"],
      "2",
    );
    case(
      &[
        "(macro (m) 1) (macro (n) (m)) (define (f) (n))",
        "(macro (m) 2)",
        "(f)",
      ],
      "2",
    );
    case(
      &[
        "(macro (m a) 1) (define (f) (m 5))",
        "(define (m a) a)",
        "(f)",
      ],
      "5",
    );
    case(&["(macro (m) 1) (define x (m))", "(macro (m) 2)", "x"], "1");
    case(
      &[
        "(macro (m) 1) (define (f) (m))",
        "(set! f 5)",
        "(macro (m) 2)",
        "f",
      ],
      "5",
    );
    case(
      &[
        "(macro (m) 1) (define (f) (m))",
        "(define (f) 5)",
        "(macro (m) 2)",
        "(f)",
      ],
      "5",
    );
    case(
      &["(macro (m) 1) (define (f) (m))", "(macro (m a) a)"],
      "foo:1:27: expected `(m a)`",
    );
    case(
      &[
        "(macro (m) 1) (define (f) (m))",
        "(macro (m a) a) (define (f) (m 2))",
        "(f)",
      ],
      "2",
    );
    case(
      &[
        "(import m) (define (g) [(m.f) (m.m 1) (m.n 2)])",
        "m: (macro (m a) [a a])",
        "(g)",
      ],
      "[[1 1] [1 1] [2 2]]",
    );
  }

  #[test]
  fn failures_change_nothing() {
    let mut vm = Vm::stress();

    vm.scope(|scope| {
      scope
        .run("foo", "(macro (m) 1) (define (f) (m)) (define (g) (m))")
        .unwrap();

      scope
        .run("foo", "(macro (m a) a) (define (f) (m 1))")
        .map(|_| ())
        .unwrap_err();

      scope.run("foo", "(macro (m) 2)").unwrap();

      let value = scope.run("foo", "[(f) (g) (m)]").unwrap();

      assert_eq!(scope.display(value), "[2 2 2]");
    });
  }
}
