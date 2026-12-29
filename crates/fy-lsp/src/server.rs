use {
  super::*,
  lsp::{
    notification::{self, Notification},
    request::{self, Request},
  },
  lsp_server::{Connection, ErrorCode, Message, Response},
  serde::{Serialize, de::DeserializeOwned},
};

pub(crate) struct Server {
  connection: Connection,
  levels: Levels,
  workspace: Workspace,
}

impl Server {
  fn capabilities() -> lsp::ServerCapabilities {
    lsp::ServerCapabilities {
      code_action_provider: Some(lsp::CodeActionProviderCapability::Options(
        lsp::CodeActionOptions {
          code_action_kinds: Some(vec![lsp::CodeActionKind::QUICKFIX]),
          ..lsp::CodeActionOptions::default()
        },
      )),
      completion_provider: Some(lsp::CompletionOptions {
        trigger_characters: Some(vec!["(".into(), ".".into()]),
        ..lsp::CompletionOptions::default()
      }),
      definition_provider: Some(lsp::OneOf::Left(true)),
      document_formatting_provider: Some(lsp::OneOf::Left(true)),
      document_highlight_provider: Some(lsp::OneOf::Left(true)),
      document_symbol_provider: Some(lsp::OneOf::Left(true)),
      folding_range_provider: Some(
        lsp::FoldingRangeProviderCapability::Simple(true),
      ),
      hover_provider: Some(lsp::HoverProviderCapability::Simple(true)),
      references_provider: Some(lsp::OneOf::Left(true)),
      rename_provider: Some(lsp::OneOf::Right(lsp::RenameOptions {
        prepare_provider: Some(true),
        work_done_progress_options: lsp::WorkDoneProgressOptions::default(),
      })),
      selection_range_provider: Some(
        lsp::SelectionRangeProviderCapability::Simple(true),
      ),
      semantic_tokens_provider: Some(
        lsp::SemanticTokensOptions {
          full: Some(lsp::SemanticTokensFullOptions::Bool(true)),
          legend: Document::legend(),
          ..lsp::SemanticTokensOptions::default()
        }
        .into(),
      ),
      signature_help_provider: Some(lsp::SignatureHelpOptions {
        trigger_characters: Some(vec![" ".into()]),
        ..lsp::SignatureHelpOptions::default()
      }),
      text_document_sync: Some(lsp::TextDocumentSyncCapability::Kind(
        lsp::TextDocumentSyncKind::INCREMENTAL,
      )),
      ..lsp::ServerCapabilities::default()
    }
  }

  fn definition(&self, params: serde_json::Value) -> Result<serde_json::Value> {
    let Some((path, span)) = self.target(&params)? else {
      return Ok(serde_json::Value::Null);
    };

    Ok(serde_json::to_value(lsp::Location {
      range: Text::new(self.source(&path)?).range(span),
      uri: self.uri(&path)?,
    })?)
  }

  fn dispatch(&self, request: lsp_server::Request) -> Result {
    let lsp_server::Request { id, method, params } = request;

    let result = match method.as_str() {
      request::CodeActionRequest::METHOD => {
        self.read(params, |document, params: lsp::CodeActionParams| {
          let path = functions::path(params.text_document.uri.as_str());

          document.code_actions(
            params,
            &self.levels,
            path.as_deref(),
            &self.workspace,
          )
        })
      }
      request::Completion::METHOD => {
        self.read(params, |document, params: lsp::CompletionParams| {
          document.completions(params.text_document_position.position)
        })
      }
      request::DocumentHighlightRequest::METHOD => self.highlights(params),
      request::DocumentSymbolRequest::METHOD => {
        self.read(params, |document, _: lsp::DocumentSymbolParams| {
          lsp::DocumentSymbolResponse::Nested(document.symbols())
        })
      }
      request::GotoDefinition::METHOD => self.definition(params),
      request::FoldingRangeRequest::METHOD => self
        .read(params, |document, _: lsp::FoldingRangeParams| {
          document.folding_ranges()
        }),
      request::Formatting::METHOD => self
        .read(params, |document, _: lsp::DocumentFormattingParams| {
          document.formatting()
        }),
      request::HoverRequest::METHOD => {
        self.read(params, |document, params: lsp::HoverParams| {
          document.hover(params.text_document_position_params.position)
        })
      }
      request::PrepareRenameRequest::METHOD => self.read(
        params,
        |document, params: lsp::TextDocumentPositionParams| {
          document.renameable(params.position).ok()
        },
      ),
      request::References::METHOD => self.references(params),
      request::Rename::METHOD => self.rename(params),
      request::SelectionRangeRequest::METHOD => {
        self.read(params, |document, params: lsp::SelectionRangeParams| {
          params
            .positions
            .into_iter()
            .map(|position| document.selection_range(position))
            .collect::<Vec<lsp::SelectionRange>>()
        })
      }
      request::SemanticTokensFullRequest::METHOD => {
        self.read(params, |document, _: lsp::SemanticTokensParams| {
          lsp::SemanticTokens {
            data: document.semantic_tokens(),
            result_id: None,
          }
        })
      }
      request::SignatureHelpRequest::METHOD => {
        self.read(params, |document, params: lsp::SignatureHelpParams| {
          document.signature_help(params.text_document_position_params.position)
        })
      }
      _ => {
        self.connection.sender.send(
          Response::new_err(
            id,
            ErrorCode::MethodNotFound as i32,
            format!("unknown method `{method}`"),
          )
          .into(),
        )?;

        return Ok(());
      }
    };

    let response = match result {
      Ok(result) => Response::new_ok(id, result),
      Err(error) => Response::new_err(
        id,
        ErrorCode::InvalidParams as i32,
        error.to_string(),
      ),
    };

    self.connection.sender.send(response.into())?;

    Ok(())
  }

  fn document<'a>(
    &'a self,
    params: &'a serde_json::Value,
  ) -> Result<(&'a str, &'a Document)> {
    let uri = params["textDocument"]["uri"].as_str().unwrap_or_default();

    let document = self
      .workspace
      .documents
      .get(uri)
      .ok_or_else(|| format!("`{uri}` is not open"))?;

    Ok((uri, document))
  }

  fn document_path(uri: &str) -> PathBuf {
    functions::path(uri).unwrap_or_else(|| uri.into())
  }

  fn highlights(&self, params: serde_json::Value) -> Result<serde_json::Value> {
    let (uri, document) = self.document(&params)?;

    let (Some(program), Some((path, span))) =
      (document.current(), self.target(&params)?)
    else {
      return Ok(serde_json::json!([]));
    };

    let highlights = program
      .uses(&Self::document_path(uri), (&path, span))
      .into_iter()
      .map(|span| lsp::DocumentHighlight {
        kind: None,
        range: document.range(span),
      })
      .collect::<Vec<lsp::DocumentHighlight>>();

    Ok(serde_json::to_value(highlights)?)
  }

  fn notify(&mut self, notification: lsp_server::Notification) -> Result {
    let lsp_server::Notification { method, params } = notification;

    match method.as_str() {
      notification::DidChangeTextDocument::METHOD => {
        if let Ok(params) =
          serde_json::from_value::<lsp::DidChangeTextDocumentParams>(params)
        {
          let uri = params.text_document.uri;

          if let Some(document) = self.workspace.documents.get_mut(uri.as_str())
          {
            for change in params.content_changes {
              document.change(change, params.text_document.version);
            }

            self.refresh(uri)?;
          }
        }
      }
      notification::DidCloseTextDocument::METHOD => {
        if let Ok(params) =
          serde_json::from_value::<lsp::DidCloseTextDocumentParams>(params)
        {
          let uri = params.text_document.uri;

          self.workspace.documents.remove(uri.as_str());

          self.refresh(uri)?;
        }
      }
      notification::DidOpenTextDocument::METHOD => {
        if let Ok(params) =
          serde_json::from_value::<lsp::DidOpenTextDocumentParams>(params)
        {
          let lsp::TextDocumentItem {
            text, uri, version, ..
          } = params.text_document;

          self
            .workspace
            .documents
            .insert(uri.as_str().into(), Document::new(text, version));

          self.refresh(uri)?;
        }
      }
      _ => {}
    }

    Ok(())
  }

  fn publish(&self, uri: lsp::Uri) -> Result {
    let document = self.workspace.documents.get(uri.as_str());

    let params = lsp::PublishDiagnosticsParams {
      diagnostics: document
        .map_or_default(|document| document.diagnostics(&self.levels)),
      uri,
      version: document.map(Document::version),
    };

    self.connection.sender.send(
      lsp_server::Notification::new(
        notification::PublishDiagnostics::METHOD.into(),
        params,
      )
      .into(),
    )?;

    Ok(())
  }

  fn read<P: DeserializeOwned, T: Serialize>(
    &self,
    params: serde_json::Value,
    f: impl FnOnce(&Document, P) -> T,
  ) -> Result<serde_json::Value> {
    let (_, document) = self.document(&params)?;

    Ok(serde_json::to_value(f(
      document,
      serde_json::from_value::<P>(params.clone())?,
    ))?)
  }

  fn references(&self, params: serde_json::Value) -> Result<serde_json::Value> {
    let (uri, document) = self.document(&params)?;

    let Some((path, span)) = self.target(&params)? else {
      return Ok(serde_json::json!([]));
    };

    let declaration = params["context"]["includeDeclaration"] != false;

    let mut locations = Vec::new();

    let mut add = |other: &Path, uri: &lsp::Uri, document: &Document| {
      let spans = document
        .current()
        .map_or_default(|program| program.uses(other, (&path, span)));

      for other_span in spans {
        if declaration || (other, other_span) != (&path, span) {
          locations.push(lsp::Location {
            range: document.range(other_span),
            uri: uri.clone(),
          });
        }
      }
    };

    let mut open = BTreeSet::new();

    for (uri, document) in &self.workspace.documents {
      let other = Self::document_path(uri);

      add(&other, &uri.parse::<lsp::Uri>()?, document);

      open.insert(other);
    }

    let is_private = Self::document_path(uri) == path
      && document
        .current()
        .is_some_and(|program| program.is_private(span));

    if is_private {
      return Ok(serde_json::to_value(locations)?);
    }

    let source = self.source(&path)?;

    let name = if span == Span::default() {
      path.file_stem().and_then(OsStr::to_str).unwrap_or_default()
    } else {
      span.text(&source)
    };

    for other in self.workspace.files().difference(&open) {
      let Some(uri) = functions::uri(other) else {
        continue;
      };

      let Ok(source) = fs::read_to_string(other) else {
        continue;
      };

      if !source.contains(name) {
        continue;
      }

      let mut document = Document::new(source, 0);

      document.set_program(document.analyze(Some(other), &self.workspace));

      add(other, &uri, &document);
    }

    Ok(serde_json::to_value(locations)?)
  }

  fn refresh(&mut self, uri: lsp::Uri) -> Result {
    let mut stale = self
      .workspace
      .documents
      .iter()
      .filter(|(other, document)| {
        *other != uri.as_str()
          && document.current().is_some_and(Program::has_imports)
      })
      .map(|(other, _)| other.clone())
      .collect::<Vec<String>>();

    stale.insert(0, uri.as_str().into());

    for uri in stale {
      let program = self.workspace.documents.get(&uri).and_then(|document| {
        document.analyze(functions::path(&uri).as_deref(), &self.workspace)
      });

      if let Some(document) = self.workspace.documents.get_mut(&uri) {
        document.set_program(program);
      }

      self.publish(uri.parse::<lsp::Uri>()?)?;
    }

    Ok(())
  }

  fn rename(&self, params: serde_json::Value) -> Result<serde_json::Value> {
    let (uri, document) = self.document(&params)?;

    let uri = uri.parse::<lsp::Uri>()?;

    let lsp::RenameParams {
      new_name,
      text_document_position,
      ..
    } = serde_json::from_value::<lsp::RenameParams>(params.clone())?;

    let edits = document.rename(
      text_document_position.position,
      &new_name,
      functions::path(uri.as_str()).as_deref(),
      &self.workspace,
    )?;

    Ok(serde_json::json!({ "changes": { uri.as_str(): edits } }))
  }

  fn roots(params: &serde_json::Value) -> Vec<PathBuf> {
    params["workspaceFolders"]
      .as_array()
      .into_iter()
      .flatten()
      .map(|folder| &folder["uri"])
      .chain([&params["rootUri"]])
      .filter_map(serde_json::Value::as_str)
      .filter_map(functions::path)
      .collect()
  }

  pub(crate) fn run() -> Result {
    let (connection, threads) = Connection::stdio();

    Self::serve(connection)?;

    threads.join()?;

    Ok(())
  }

  fn serve(connection: Connection) -> Result {
    let params =
      connection.initialize(serde_json::to_value(Self::capabilities())?)?;

    let options = match Options::read(&params) {
      Ok(options) => options,
      Err(error) => {
        connection.sender.send(
          lsp_server::Notification::new(
            notification::ShowMessage::METHOD.into(),
            lsp::ShowMessageParams {
              message: format!(
                "`initializationOptions` can't be read: {error}"
              ),
              typ: lsp::MessageType::WARNING,
            },
          )
          .into(),
        )?;

        Options::default()
      }
    };

    let mut server = Self {
      connection,
      levels: options.lints,
      workspace: Workspace {
        documents: BTreeMap::new(),
        roots: Self::roots(&params),
      },
    };

    while let Ok(message) = server.connection.receiver.recv() {
      match message {
        Message::Notification(notification) => server.notify(notification)?,
        Message::Request(request) => {
          if server.connection.handle_shutdown(&request)? {
            break;
          }

          server.dispatch(request)?;
        }
        Message::Response(_) => {}
      }
    }

    Ok(())
  }

  fn source(&self, path: &Path) -> io::Result<String> {
    self
      .workspace
      .documents
      .iter()
      .find(|(uri, _)| Self::document_path(uri) == path)
      .map_or_else(
        || fs::read_to_string(path),
        |(_, document)| Ok(document.source().into()),
      )
  }

  fn target(
    &self,
    params: &serde_json::Value,
  ) -> Result<Option<(PathBuf, Span)>> {
    let (uri, document) = self.document(params)?;

    let position =
      serde_json::from_value::<lsp::Position>(params["position"].clone())?;

    let path = Self::document_path(uri);

    Ok(document.current().and_then(|program| {
      let (referent, _) = program.referent(document.offset(position))?;

      let (path, span) = program.target(&referent, &path)?;

      Some((path.to_path_buf(), span))
    }))
  }

  fn uri(&self, path: &Path) -> Result<lsp::Uri> {
    if let Some(uri) = self
      .workspace
      .documents
      .keys()
      .find(|uri| Self::document_path(uri) == path)
    {
      return Ok(uri.parse::<lsp::Uri>()?);
    }

    Ok(functions::uri(path).ok_or("path is not a valid location")?)
  }
}

#[cfg(test)]
mod tests {
  use {
    super::*, pretty_assertions::assert_eq, proptest::prelude::*,
    serde_json::json,
  };

  struct Client {
    connection: Connection,
    id: i32,
    thread: std::thread::JoinHandle<Result>,
  }

  impl Client {
    fn finish(mut self) {
      self.request("shutdown", json!(null));

      self.notify("exit", json!(null));

      self.thread.join().unwrap().unwrap();
    }

    fn new() -> Self {
      Self::start(json!({ "capabilities": {} }))
    }

    fn notify(&self, method: &str, params: serde_json::Value) {
      self
        .connection
        .sender
        .send(
          lsp_server::Notification {
            method: method.into(),
            params,
          }
          .into(),
        )
        .unwrap();
    }

    fn open(&self, text: &str) -> serde_json::Value {
      self.open_file("file:///foo.fy", text)
    }

    fn open_file(&self, uri: &str, text: &str) -> serde_json::Value {
      self.notify(
        "textDocument/didOpen",
        json!({
          "textDocument": {
            "languageId": "fy",
            "text": text,
            "uri": uri,
            "version": 1,
          },
        }),
      );

      self.published()
    }

    fn published(&self) -> serde_json::Value {
      match self.connection.receiver.recv().unwrap() {
        Message::Notification(notification) => notification.params,
        message => panic!("unexpected message: {message:?}"),
      }
    }

    fn request(&mut self, method: &str, params: serde_json::Value) -> Response {
      self.id += 1;

      self
        .connection
        .sender
        .send(
          lsp_server::Request {
            id: self.id.into(),
            method: method.into(),
            params,
          }
          .into(),
        )
        .unwrap();

      match self.connection.receiver.recv().unwrap() {
        Message::Response(response) => response,
        message => panic!("unexpected message: {message:?}"),
      }
    }

    fn result(
      &mut self,
      method: &str,
      params: &serde_json::Value,
    ) -> serde_json::Value {
      self
        .request(method, params.clone())
        .response_result
        .unwrap()
    }

    fn start(params: serde_json::Value) -> Self {
      let (server, connection) = Connection::memory();

      let mut client = Self {
        connection,
        id: 0,
        thread: std::thread::spawn(|| Server::serve(server)),
      };

      client.request("initialize", params);

      client.notify("initialized", json!({}));

      client
    }

    fn with_options(options: serde_json::Value) -> Self {
      Self::start(json!({
        "capabilities": {},
        "initializationOptions": options,
      }))
    }
  }

  fn range(start: (u32, u32), end: (u32, u32)) -> serde_json::Value {
    json!({
      "end": { "character": end.1, "line": end.0 },
      "start": { "character": start.1, "line": start.0 },
    })
  }

  #[test]
  fn diagnostics_follow_edits() {
    let client = Client::new();

    assert_eq!(
      client.open("(print \"𝒳\"\n  nil)"),
      json!({ "diagnostics": [], "uri": "file:///foo.fy", "version": 1 })
    );

    client.notify(
      "textDocument/didChange",
      json!({
        "contentChanges": [
          { "range": range((0, 11), (1, 1)), "text": " " },
          { "range": range((0, 13), (0, 16)), "text": "1x" },
        ],
        "textDocument": { "uri": "file:///foo.fy", "version": 2 },
      }),
    );

    assert_eq!(
      client.published(),
      json!({
        "diagnostics": [{
          "message": "invalid number `1x`",
          "range": range((0, 13), (0, 15)),
          "severity": 1,
          "source": "fy",
        }],
        "uri": "file:///foo.fy",
        "version": 2,
      })
    );

    client.notify(
      "textDocument/didClose",
      json!({ "textDocument": { "uri": "file:///foo.fy" } }),
    );

    assert_eq!(
      client.published(),
      json!({ "diagnostics": [], "uri": "file:///foo.fy" })
    );

    client.finish();
  }

  #[test]
  fn warnings() {
    let client = Client::new();

    assert_eq!(
      client.open("(fn () (let (foo 1) 2))"),
      json!({
        "diagnostics": [{
          "code": "unused-variable",
          "message": "`foo` is never used",
          "range": range((0, 13), (0, 16)),
          "severity": 2,
          "source": "fy",
          "tags": [1],
        }],
        "uri": "file:///foo.fy",
        "version": 1,
      })
    );

    client.finish();
  }

  #[test]
  fn levels() {
    let client = Client::with_options(json!({
      "lints": {
        "unreachable-code": "error",
        "unused-variable": "off",
      },
    }));

    assert_eq!(
      client.open("(fn () (let (foo 1) 2) (match 1 _ => 1 2 => 2))"),
      json!({
        "diagnostics": [{
          "code": "unreachable-code",
          "message": "this never runs",
          "range": range((0, 44), (0, 45)),
          "severity": 1,
          "source": "fy",
          "tags": [1],
        }],
        "uri": "file:///foo.fy",
        "version": 1,
      })
    );

    client.finish();
  }

  #[test]
  fn invalid_options() {
    let client =
      Client::with_options(json!({ "lints": { "unused-variable": "foo" } }));

    assert_eq!(
      client.published(),
      json!({
        "message": "`initializationOptions` can't be read: unknown variant `foo`, expected one of `error`, `off`, `warning`",
        "type": 2,
      })
    );

    assert_eq!(
      client.open("(fn () (let (foo 1) 2))"),
      json!({
        "diagnostics": [{
          "code": "unused-variable",
          "message": "`foo` is never used",
          "range": range((0, 13), (0, 16)),
          "severity": 2,
          "source": "fy",
          "tags": [1],
        }],
        "uri": "file:///foo.fy",
        "version": 1,
      })
    );

    client.finish();
  }

  #[test]
  fn requests() {
    let mut client = Client::new();

    client.open("(define (foo) 1)\n(struct Bar\n  baz)\n(print 1)\n( a )");

    let document = json!({ "uri": "file:///foo.fy" });

    let mut case = |method: &str, params, expected| {
      assert_eq!(
        client.request(method, params).response_result.unwrap(),
        expected
      );
    };

    case(
      "textDocument/documentSymbol",
      json!({ "textDocument": document }),
      json!([
        {
          "kind": 12,
          "name": "foo",
          "range": range((0, 0), (0, 16)),
          "selectionRange": range((0, 9), (0, 12)),
        },
        {
          "kind": 23,
          "name": "Bar",
          "range": range((1, 0), (2, 6)),
          "selectionRange": range((1, 8), (1, 11)),
        },
      ]),
    );

    case(
      "textDocument/foldingRange",
      json!({ "textDocument": document }),
      json!([{ "endLine": 2, "startLine": 1 }]),
    );

    case(
      "textDocument/formatting",
      json!({
        "options": { "insertSpaces": true, "tabSize": 2 },
        "textDocument": document,
      }),
      json!([{
        "newText":
          "(define (foo) 1)\n(struct Bar\n  baz)\n(print 1)\n(a)\n",
        "range": range((0, 0), (4, 5)),
      }]),
    );

    case(
      "textDocument/selectionRange",
      json!({
        "positions": [{ "character": 10, "line": 0 }],
        "textDocument": document,
      }),
      json!([{
        "parent": {
          "parent": {
            "parent": { "range": range((0, 0), (4, 5)) },
            "range": range((0, 0), (0, 16)),
          },
          "range": range((0, 8), (0, 13)),
        },
        "range": range((0, 9), (0, 12)),
      }]),
    );

    assert_eq!(
      client
        .request("foo", json!(null))
        .response_result
        .unwrap_err()
        .message,
      "unknown method `foo`"
    );

    client.finish();
  }

  #[test]
  fn code_actions() {
    let mut client = Client::new();

    let source = "(fn () (let (foo 1) 2))";

    client.open(source);

    let diagnostic = json!({
      "code": "unused-variable",
      "message": "`foo` is never used",
      "range": range((0, 13), (0, 16)),
      "severity": 2,
      "source": "fy",
      "tags": [1],
    });

    let params = json!({
      "context": { "diagnostics": [] },
      "range": range((0, 13), (0, 16)),
      "textDocument": { "uri": "file:///foo.fy" },
    });

    assert_eq!(
      client.result("textDocument/codeAction", &params),
      json!([
        {
          "diagnostics": [diagnostic],
          "edit": {
            "changes": {
              "file:///foo.fy": [{
                "newText": "_foo",
                "range": range((0, 13), (0, 16)),
              }],
            },
          },
          "isPreferred": true,
          "kind": "quickfix",
          "title": "Rename to `_foo`",
        },
        {
          "diagnostics": [diagnostic],
          "edit": {
            "changes": {
              "file:///foo.fy": [{
                "newText": "#;(allow unused-variable)\n",
                "range": range((0, 0), (0, 0)),
              }],
            },
          },
          "isPreferred": false,
          "kind": "quickfix",
          "title": "Allow `unused-variable` here",
        },
      ])
    );

    client.finish();
  }

  #[test]
  fn code_actions_can_be_left_out() {
    #[track_caller]
    fn case(options: serde_json::Value, context: serde_json::Value) {
      let mut client = Client::with_options(options);

      client.open("(fn (foo) 1)");

      assert_eq!(
        client.result(
          "textDocument/codeAction",
          &json!({
            "context": context,
            "range": range((0, 5), (0, 5)),
            "textDocument": { "uri": "file:///foo.fy" },
          }),
        ),
        json!([])
      );

      client.finish();
    }

    case(
      json!({ "lints": { "unused-variable": "off" } }),
      json!({ "diagnostics": [] }),
    );
    case(
      json!({}),
      json!({ "diagnostics": [], "only": ["refactor"] }),
    );
  }

  #[test]
  fn invalid_notifications_are_ignored() {
    let client = Client::new();

    for method in ["didChange", "didClose", "didOpen"] {
      client.notify(&format!("textDocument/{method}"), json!({}));
    }

    client.open("");

    client.finish();
  }

  #[test]
  fn library() {
    let mut client = Client::new();

    client.open("(import fy/json)\n(json.parse \"1\")");

    let position = json!({
      "position": { "character": 7, "line": 1 },
      "textDocument": { "uri": "file:///foo.fy" },
    });

    assert_eq!(
      client.result("textDocument/definition", &position),
      json!(null)
    );

    assert_eq!(
      client.result("textDocument/hover", &position),
      json!({
        "contents": {
          "kind": "markdown",
          "value": "```fy\n(parse text)\n```\n\nthe value that some JSON stands for",
        },
        "range": range((1, 6), (1, 11)),
      })
    );

    client.finish();
  }

  #[test]
  fn modules() {
    let mut client = Client::new();

    client.open_file(
      "file:///lib/bar.fy",
      "(export baz)\n; adds one\n(define (baz x) (+ x 1))",
    );

    assert_eq!(
      client.open("(import lib/bar)\n(import nope)\n(bar.baz 1)\n(bar.bob)"),
      json!({
        "diagnostics": [
          {
            "message": "module `nope` was not found",
            "range": range((1, 8), (1, 12)),
            "severity": 1,
            "source": "fy",
          },
          {
            "message": "`lib/bar` does not export `bob`",
            "range": range((3, 1), (3, 8)),
            "severity": 1,
            "source": "fy",
          },
        ],
        "uri": "file:///foo.fy",
        "version": 1,
      })
    );

    let position = json!({
      "position": { "character": 6, "line": 2 },
      "textDocument": { "uri": "file:///foo.fy" },
    });

    let definition = json!({
      "range": range((2, 9), (2, 12)),
      "uri": "file:///lib/bar.fy",
    });

    assert_eq!(
      client.result("textDocument/definition", &position),
      definition
    );

    assert_eq!(
      client.result("textDocument/hover", &position),
      json!({
        "contents": {
          "kind": "markdown",
          "value": "```fy\n(baz x)\n```\n\nadds one",
        },
        "range": range((2, 5), (2, 8)),
      })
    );

    let mut references = |declaration: bool| {
      client.result(
        "textDocument/references",
        &json!({
          "context": { "includeDeclaration": declaration },
          "position": { "character": 6, "line": 2 },
          "textDocument": { "uri": "file:///foo.fy" },
        }),
      )
    };

    let uses = [
      json!({ "range": range((2, 5), (2, 8)), "uri": "file:///foo.fy" }),
      json!({ "range": range((0, 8), (0, 11)), "uri": "file:///lib/bar.fy" }),
    ];

    assert_eq!(references(false), json!(uses));
    assert_eq!(references(true), json!([uses[0], uses[1], definition]));

    assert_eq!(
      client.result(
        "textDocument/completion",
        &json!({
          "position": { "character": 5, "line": 2 },
          "textDocument": { "uri": "file:///foo.fy" },
        })
      ),
      json!([{
        "detail": "(baz x)",
        "documentation": "adds one",
        "kind": 3,
        "label": "baz",
      }])
    );

    client.finish();
  }

  #[test]
  fn references_in_closed_files() {
    let directory = tempfile::tempdir().unwrap();

    let uri = |name: &str| {
      functions::uri(&directory.path().join(name))
        .unwrap()
        .to_string()
    };

    let bar = "(import foo)\n(foo.a)";

    for (name, source) in [
      (".baz.fy", bar),
      ("bar.fy", bar),
      ("bar.txt", bar),
      ("bob.fy", "(foo.a"),
      ("foo.fy", ""),
      ("qux.fy", "(define (a) 1)\n(a)"),
    ] {
      fs::write(directory.path().join(name), source).unwrap();
    }

    let mut client = Client::start(json!({
      "capabilities": {},
      "rootUri": uri(""),
    }));

    client.open_file(
      &uri("foo.fy"),
      "(define (a) 1)\n(define (b) (a))\n(b)\n(export a)",
    );

    let mut case = |position: (u32, u32), expected: serde_json::Value| {
      assert_eq!(
        client.result(
          "textDocument/references",
          &json!({
            "context": { "includeDeclaration": false },
            "position": { "character": position.1, "line": position.0 },
            "textDocument": { "uri": uri("foo.fy") },
          }),
        ),
        expected
      );
    };

    case(
      (0, 9),
      json!([
        { "range": range((1, 13), (1, 14)), "uri": uri("foo.fy") },
        { "range": range((3, 8), (3, 9)), "uri": uri("foo.fy") },
        { "range": range((1, 5), (1, 6)), "uri": uri("bar.fy") },
      ]),
    );
    case(
      (1, 9),
      json!([{ "range": range((2, 1), (2, 2)), "uri": uri("foo.fy") }]),
    );

    client.finish();
  }

  #[test]
  fn active_parameters() {
    #[track_caller]
    fn case(call: &str, expected: usize) {
      let mut client = Client::new();

      client.open(&format!("(define (foo a b: c:) nil)\n{call}"));

      assert_eq!(
        client.result(
          "textDocument/signatureHelp",
          &json!({
            "position": { "character": call.len() - 1, "line": 1 },
            "textDocument": { "uri": "file:///foo.fy" },
          }),
        )["activeParameter"],
        expected
      );

      client.finish();
    }

    case("(foo )", 0);
    case("(foo 1)", 0);
    case("(foo 1 )", 2);
    case("(foo 1 c: 3)", 2);
    case("(foo 1 b: )", 1);
    case("(foo c: 3 1)", 0);
  }

  #[test]
  fn names() {
    let mut client = Client::new();

    client.open(
      "(define (foo a b: 1) (+ a b))\n(let (x 2) (foo x b: 3) {x:})\n(if x 1 2)",
    );

    let position = |line: u32, character: u32| {
      json!({
        "position": { "character": character, "line": line },
        "textDocument": { "uri": "file:///foo.fy" },
      })
    };

    assert_eq!(
      client.result("textDocument/definition", &position(1, 12)),
      json!({ "range": range((0, 9), (0, 12)), "uri": "file:///foo.fy" })
    );

    assert_eq!(
      client.result("textDocument/documentHighlight", &position(1, 6)),
      json!([
        { "range": range((1, 6), (1, 7)) },
        { "range": range((1, 16), (1, 17)) },
        { "range": range((1, 25), (1, 26)) },
      ])
    );

    assert_eq!(
      client.result("textDocument/hover", &position(2, 2))["contents"]["value"],
      "```fy\n(if test then else)\n```"
    );

    assert_eq!(
      client.result("textDocument/prepareRename", &position(1, 6)),
      range((1, 6), (1, 7))
    );

    assert_eq!(
      client.result("textDocument/prepareRename", &position(0, 15)),
      json!(null)
    );

    let help = client.result("textDocument/signatureHelp", &position(1, 18));

    assert_eq!(help["activeParameter"], 1);
    assert_eq!(help["signatures"][0]["label"], "(foo a b: 1)");
    assert_eq!(
      help["signatures"][0]["parameters"],
      json!([{ "label": "a" }, { "label": "b: 1" }])
    );

    let mut rename = |line, character, name: &str| {
      let mut params = position(line, character);

      params["newName"] = name.into();

      client
        .request("textDocument/rename", params)
        .response_result
        .map(|result| result["changes"]["file:///foo.fy"].clone())
        .map_err(|error| error.message)
    };

    assert_eq!(
      rename(1, 6, "y"),
      Ok(json!([
        { "newText": "y", "range": range((1, 6), (1, 7)) },
        { "newText": "y", "range": range((1, 16), (1, 17)) },
        { "newText": " y", "range": range((1, 27), (1, 27)) },
      ]))
    );

    assert_eq!(
      rename(1, 6, "foo"),
      Err("`foo` would clash with another name".into())
    );
    assert_eq!(
      rename(1, 6, "1y"),
      Err("`1y` can't be used as a name".into())
    );
    assert_eq!(
      rename(0, 23, "y"),
      Err("only names from this file can be renamed".into())
    );
    assert_eq!(
      rename(0, 26, "y"),
      Err("labels can't be renamed, calls spell them out".into())
    );

    client.finish();
  }

  #[test]
  fn macros() {
    let mut client = Client::new();

    client
      .open("(macro (foo a b ...) (let (c a) b ... c))\n(let (d 1) (foo d d))");

    let position = |line: u32, character: u32| {
      json!({
        "position": { "character": character, "line": line },
        "textDocument": { "uri": "file:///foo.fy" },
      })
    };

    assert_eq!(
      client.result("textDocument/definition", &position(1, 13)),
      json!({ "range": range((0, 8), (0, 11)), "uri": "file:///foo.fy" })
    );

    assert_eq!(
      client.result("textDocument/hover", &position(1, 13))["contents"]["value"],
      "```fy\n(foo a b ...)\n```"
    );

    assert_eq!(
      client.result("textDocument/documentHighlight", &position(1, 6)),
      json!([
        { "range": range((1, 6), (1, 7)) },
        { "range": range((1, 16), (1, 17)) },
        { "range": range((1, 18), (1, 19)) },
      ])
    );

    client.finish();
  }

  #[test]
  fn templates() {
    #[track_caller]
    fn case(source: &str, name: &str, expected: Result<&[u32], &str>) {
      let mut client = Client::new();

      client.open(source);

      let result = client
        .request(
          "textDocument/rename",
          json!({
            "newName": name,
            "position": { "character": 8, "line": 0 },
            "textDocument": { "uri": "file:///foo.fy" },
          }),
        )
        .response_result
        .map_err(|error| error.message)
        .map(|result| {
          result["changes"]["file:///foo.fy"]
            .as_array()
            .unwrap()
            .iter()
            .map(|edit| edit["range"]["start"]["character"].clone())
            .collect::<Vec<serde_json::Value>>()
        });

      assert_eq!(
        result,
        expected
          .map(|starts| starts.iter().map(|start| json!(start)).collect())
          .map_err(Into::into)
      );

      client.finish();
    }

    case("(define foo 1) (macro (m a) [a foo])", "bar", Ok(&[8, 31]));
    case(
      "(define foo 1) (macro (m) foo) (let (foo 2) (m))",
      "bar",
      Ok(&[8, 26]),
    );
    case(
      "(define foo 1) (macro (m a) [a foo])",
      "a",
      Err("`a` would clash with another name"),
    );
    case(
      "(define foo 1) (macro (m) (let (a 1) [a foo]))",
      "a",
      Err("`a` would clash with another name"),
    );
  }

  #[test]
  fn completions() {
    let mut client = Client::new();

    client.open("(define foo 1)\n(let (bar 2) b)\n(let (bob 3) 1)\n; b");

    let mut labels = |line: u32, character: u32| {
      client
        .result(
          "textDocument/completion",
          &json!({
            "position": { "character": character, "line": line },
            "textDocument": { "uri": "file:///foo.fy" },
          }),
        )
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["label"].as_str().unwrap().to_string())
        .filter(|label| {
          ["bar", "bob", "foo", "let", "map"].contains(&label.as_str())
        })
        .collect::<Vec<String>>()
    };

    assert_eq!(labels(1, 14), ["bar", "foo", "let", "map"]);
    assert_eq!(labels(3, 3), Vec::<String>::new());

    client.finish();
  }

  #[test]
  fn semantic_tokens() {
    let mut client = Client::new();

    client.open("(define (f x)\n  (+ x 1)) ; a\n\"\"\"\nb\n\"\"\"");

    assert_eq!(
      client.result(
        "textDocument/semanticTokens/full",
        &json!({ "textDocument": { "uri": "file:///foo.fy" } })
      ),
      json!({ "data": [
        0, 1, 6, 2, 0,
        0, 8, 1, 1, 0,
        0, 2, 1, 10, 0,
        1, 3, 1, 1, 0,
        0, 2, 1, 10, 0,
        0, 2, 1, 5, 0,
        0, 4, 3, 0, 0,
        1, 0, 3, 8, 0,
        1, 0, 1, 8, 0,
        1, 0, 3, 8, 0,
      ] })
    );

    client.finish();
  }

  #[test]
  fn completions_survive_syntax_errors() {
    let mut client = Client::new();

    client.open("; bar\n(define (foo a) a)");

    client.notify(
      "textDocument/didChange",
      json!({
        "contentChanges": [{ "text": "(ō" }],
        "textDocument": { "uri": "file:///foo.fy", "version": 2 },
      }),
    );

    client.published();

    let items = client.result(
      "textDocument/completion",
      &json!({
        "position": { "character": 2, "line": 0 },
        "textDocument": { "uri": "file:///foo.fy" },
      }),
    );

    assert_eq!(
      items
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["label"] == "foo"),
      Some(&json!({
        "detail": "(foo a)",
        "documentation": "bar",
        "kind": 3,
        "label": "foo",
      }))
    );

    client.finish();
  }

  fn source(pieces: usize) -> impl Strategy<Value = String> {
    prop::collection::vec(
      prop::sample::select(vec![
        "(define (foo a b: 1) (+ a b)) ",
        "(define bar [1 2]) ",
        "(macro (baz a ...) (let (b 1) [a ... b])) ",
        "(struct Bob x y:) ",
        "(import bar only: [foo]) ",
        "(import bar) ",
        "(export foo) ",
        "(foo 1 b: bar) ",
        "(baz foo bar) ",
        "(bar.foo) ",
        "(let (a 1 {b: [c & d]} foo) (set! a b) ",
        "(match bar (Bob x y:) => x _ => \"{bar}\") ",
        "(try (foo) (catch (Error a) => a)) ",
        "\"λ😀{foo}\" ",
        "'(a ,b) ",
        "; foo ",
        "#;",
        "foo",
        "bar.",
        "b:",
        "(",
        ")",
        "[",
        "]",
        "{",
        "}",
        "\"",
        ". ",
        "... ",
        "=> ",
        "& ",
      ]),
      0..pieces,
    )
    .prop_map(|pieces| pieces.concat())
  }

  proptest! {
    #![proptest_config(ProptestConfig {
      failure_persistence: None,
      ..ProptestConfig::default()
    })]

    #[test]
    fn edited_documents_match_fresh_ones(
      text in source(12),
      insertion in source(3),
      (start, end, cursor) in any::<(
        prop::sample::Index,
        prop::sample::Index,
        prop::sample::Index,
      )>(),
    ) {
      let offsets = |text: &str| {
        text
          .char_indices()
          .map(|(index, _)| index)
          .chain([text.len()])
          .collect::<Vec<usize>>()
      };

      let position = |text: &str, offset: usize| {
        json!({
          "character": text[..offset].encode_utf16().count(),
          "line": 0,
        })
      };

      let (start, end) =
        (*start.get(&offsets(&text)), *end.get(&offsets(&text)));

      let (start, end) = (start.min(end), start.max(end));

      let edited = format!("{}{insertion}{}", &text[..start], &text[end..]);

      let cursor = position(&edited, *cursor.get(&offsets(&edited)));

      let mut client = Client::new();

      client.open(&text);

      client.notify(
        "textDocument/didChange",
        json!({
          "contentChanges": [{
            "range": {
              "end": position(&text, end),
              "start": position(&text, start),
            },
            "text": insertion,
          }],
          "textDocument": { "uri": "file:///foo.fy", "version": 2 },
        }),
      );

      let mut fresh = Client::new();

      assert_eq!(
        client.published()["diagnostics"],
        fresh.open(&edited)["diagnostics"]
      );

      for method in [
        "completion",
        "definition",
        "documentHighlight",
        "documentSymbol",
        "foldingRange",
        "formatting",
        "hover",
        "prepareRename",
        "references",
        "rename",
        "selectionRange",
        "semanticTokens/full",
        "signatureHelp",
      ] {
        let method = format!("textDocument/{method}");

        let params = json!({
          "context": { "includeDeclaration": true },
          "newName": "qux",
          "options": { "insertSpaces": true, "tabSize": 2 },
          "position": cursor,
          "positions": [cursor],
          "textDocument": { "uri": "file:///foo.fy" },
        });

        assert_eq!(
          client.request(&method, params.clone()).response_result.ok(),
          fresh.request(&method, params).response_result.ok(),
          "{method} {edited}"
        );
      }

      client.finish();
      fresh.finish();
    }
  }
}
