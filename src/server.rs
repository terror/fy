use {
  super::*,
  lsp::{
    notification::{self, Notification},
    request::{self, Request},
  },
  lsp_server::{Connection, ErrorCode, Message, Response},
  serde::{Serialize, de::DeserializeOwned},
};

type Result<T = (), E = Box<dyn std::error::Error + Send + Sync>> =
  std::result::Result<T, E>;

pub(crate) struct Server {
  connection: Connection,
  documents: BTreeMap<String, Document>,
}

impl Server {
  fn capabilities() -> lsp::ServerCapabilities {
    lsp::ServerCapabilities {
      document_formatting_provider: Some(lsp::OneOf::Left(true)),
      document_symbol_provider: Some(lsp::OneOf::Left(true)),
      folding_range_provider: Some(
        lsp::FoldingRangeProviderCapability::Simple(true),
      ),
      selection_range_provider: Some(
        lsp::SelectionRangeProviderCapability::Simple(true),
      ),
      text_document_sync: Some(lsp::TextDocumentSyncCapability::Kind(
        lsp::TextDocumentSyncKind::INCREMENTAL,
      )),
      ..lsp::ServerCapabilities::default()
    }
  }

  fn dispatch(&self, request: lsp_server::Request) -> Result {
    let lsp_server::Request { id, method, params } = request;

    let result = match method.as_str() {
      request::DocumentSymbolRequest::METHOD => {
        self.read(params, |document, _: lsp::DocumentSymbolParams| {
          lsp::DocumentSymbolResponse::Nested(document.symbols())
        })
      }
      request::FoldingRangeRequest::METHOD => self
        .read(params, |document, _: lsp::FoldingRangeParams| {
          document.folding_ranges()
        }),
      request::Formatting::METHOD => self
        .read(params, |document, _: lsp::DocumentFormattingParams| {
          document.formatting()
        }),
      request::SelectionRangeRequest::METHOD => {
        self.read(params, |document, params: lsp::SelectionRangeParams| {
          params
            .positions
            .into_iter()
            .map(|position| document.selection_range(position))
            .collect::<Vec<lsp::SelectionRange>>()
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

  fn notify(&mut self, notification: lsp_server::Notification) -> Result {
    let lsp_server::Notification { method, params } = notification;

    match method.as_str() {
      notification::DidChangeTextDocument::METHOD => {
        let params =
          serde_json::from_value::<lsp::DidChangeTextDocumentParams>(params)?;

        let uri = params.text_document.uri;

        if let Some(document) = self.documents.get_mut(uri.as_str()) {
          for change in params.content_changes {
            document.change(change, params.text_document.version);
          }

          self.publish(uri)?;
        }
      }
      notification::DidCloseTextDocument::METHOD => {
        let uri =
          serde_json::from_value::<lsp::DidCloseTextDocumentParams>(params)?
            .text_document
            .uri;

        self.documents.remove(uri.as_str());

        self.publish(uri)?;
      }
      notification::DidOpenTextDocument::METHOD => {
        let lsp::TextDocumentItem {
          text, uri, version, ..
        } = serde_json::from_value::<lsp::DidOpenTextDocumentParams>(params)?
          .text_document;

        self
          .documents
          .insert(uri.as_str().into(), Document::new(text, version));

        self.publish(uri)?;
      }
      _ => {}
    }

    Ok(())
  }

  fn publish(&self, uri: lsp::Uri) -> Result {
    let document = self.documents.get(uri.as_str());

    let params = lsp::PublishDiagnosticsParams {
      diagnostics: document.map_or_default(Document::diagnostics),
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
    let uri = params["textDocument"]["uri"].as_str().unwrap_or_default();

    let document = self
      .documents
      .get(uri)
      .ok_or_else(|| format!("`{uri}` is not open"))?;

    Ok(serde_json::to_value(f(
      document,
      serde_json::from_value::<P>(params.clone())?,
    ))?)
  }

  pub(crate) fn run() -> Result {
    let (connection, threads) = Connection::stdio();

    Self::serve(connection)?;

    threads.join()?;

    Ok(())
  }

  fn serve(connection: Connection) -> Result {
    connection.initialize(serde_json::to_value(Self::capabilities())?)?;

    let mut server = Self {
      connection,
      documents: BTreeMap::new(),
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
}

#[cfg(test)]
mod tests {
  use {super::*, pretty_assertions::assert_eq, serde_json::json};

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
      let (server, connection) = Connection::memory();

      let mut client = Self {
        connection,
        id: 0,
        thread: std::thread::spawn(|| Server::serve(server)),
      };

      client.request("initialize", json!({ "capabilities": {} }));

      client.notify("initialized", json!({}));

      client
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
      self.notify(
        "textDocument/didOpen",
        json!({
          "textDocument": {
            "languageId": "fy",
            "text": text,
            "uri": "file:///foo.fy",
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
      client.open("(foo \"𝒳\"\n  bar)"),
      json!({ "diagnostics": [], "uri": "file:///foo.fy", "version": 1 })
    );

    client.notify(
      "textDocument/didChange",
      json!({
        "contentChanges": [
          { "range": range((0, 9), (1, 1)), "text": " " },
          { "range": range((0, 11), (0, 14)), "text": "1x" },
        ],
        "textDocument": { "uri": "file:///foo.fy", "version": 2 },
      }),
    );

    assert_eq!(
      client.published(),
      json!({
        "diagnostics": [{
          "message": "invalid number `1x`",
          "range": range((0, 11), (0, 13)),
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
}
