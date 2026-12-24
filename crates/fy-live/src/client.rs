use super::*;

#[derive(Debug)]
pub struct Client {
  pub events: Receiver<Event>,
  pub requests: Sender<Request>,
}

impl Client {
  pub fn connect(path: &Utf8Path) -> Result<Self> {
    let stream = Address::load(path)?
      .connect()
      .context(error::Connect { path })?;

    let (requests, events) = bridge(stream).context(error::Connect { path })?;

    Ok(Self { events, requests })
  }
}
