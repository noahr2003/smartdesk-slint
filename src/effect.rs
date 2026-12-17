use std::sync::mpsc::Sender;

// TODO
pub enum Effect<Message> {
    None,
    Sync(Message),
    Async(Box<dyn FnOnce(Sender<Message>)>) 
}

impl<Message> Effect<Message> {
    pub fn none() -> Self {
        Self::None
    }
    // Send message immediately
    pub fn sync(msg: Message) -> Self {
        Self::Sync(msg)
    }

    pub fn a_sync<F: FnOnce(Sender<Message>) + 'static>(f: F) -> Self {
        Self::Async(Box::new(f))
    }
}