use crate::core;
use crate::subscription::{Event, Hasher, Recipe};
use crate::{BoxFuture, MaybeSend};

use futures::channel::mpsc;
use futures::sink::{Sink, SinkExt};
use rustc_hash::FxHashMap;

use std::hash::Hasher as _;

/// A registry of subscription streams.
///
/// If you have an application that continuously returns a [`Subscription`],
/// you can use a [`Tracker`] to keep track of the different recipes and keep
/// its executions alive.
///
/// [`Subscription`]: crate::Subscription
#[derive(Debug, Default)]
pub struct Tracker {
    subscriptions: FxHashMap<u64, Execution>,
}

#[derive(Debug)]
pub struct Execution {
    _cancel: futures::channel::oneshot::Sender<()>,
    listener: Option<mpsc::UnboundedSender<Event>>,
}

/// How many events a subscription may leave unread before the ones that a
/// later event makes out of date are no longer queued.
const MAX_BACKLOG: usize = 100;

/// Whether a later event of the same kind says all that this one does.
fn is_superseded(event: &Event) -> bool {
    matches!(
        event,
        Event::Interaction {
            event: core::Event::Mouse(core::mouse::Event::CursorMoved { .. })
                | core::Event::Window(core::window::Event::RedrawRequested(_)),
            ..
        }
    )
}

impl Tracker {
    /// Creates a new empty [`Tracker`].
    pub fn new() -> Self {
        Self {
            subscriptions: FxHashMap::default(),
        }
    }

    /// Updates the [`Tracker`] with the given [`Subscription`].
    ///
    /// A [`Subscription`] can cause new streams to be spawned or old streams
    /// to be closed.
    ///
    /// The [`Tracker`] keeps track of these streams between calls to this
    /// method:
    ///
    /// - If the provided [`Subscription`] contains a new [`Recipe`] that is
    ///   currently not being run, it will spawn a new stream and keep it alive.
    /// - On the other hand, if a [`Recipe`] is currently in execution and the
    ///   provided [`Subscription`] does not contain it anymore, then the
    ///   [`Tracker`] will close and drop the relevant stream.
    ///
    /// It returns a list of futures that need to be spawned to materialize
    /// the [`Tracker`] changes.
    ///
    /// [`Recipe`]: crate::subscription::Recipe
    /// [`Subscription`]: crate::Subscription
    pub fn update<Message, Receiver>(
        &mut self,
        recipes: impl Iterator<Item = Box<dyn Recipe<Output = Message>>>,
        receiver: Receiver,
    ) -> Vec<BoxFuture<()>>
    where
        Message: 'static + MaybeSend,
        Receiver: 'static + Sink<Message, Error = mpsc::SendError> + Unpin + MaybeSend + Clone,
    {
        use futures::stream::StreamExt;

        let mut futures: Vec<BoxFuture<()>> = Vec::new();
        let mut alive = std::collections::HashSet::new();

        for recipe in recipes {
            let id = {
                let mut hasher = Hasher::default();
                recipe.hash(&mut hasher);

                hasher.finish()
            };

            let _ = alive.insert(id);

            if self.subscriptions.contains_key(&id) {
                continue;
            }

            let (cancel, mut canceled) = futures::channel::oneshot::channel();

            // TODO: Use bus if/when it supports async
            let (event_sender, event_receiver) = mpsc::unbounded();

            let mut receiver = receiver.clone();
            let mut stream = recipe.stream(event_receiver.boxed());

            let future = async move {
                loop {
                    let select = futures::future::select(&mut canceled, stream.next());

                    match select.await {
                        futures::future::Either::Left(_)
                        | futures::future::Either::Right((None, _)) => break,
                        futures::future::Either::Right((Some(message), _)) => {
                            let _ = receiver.send(message).await;
                        }
                    }
                }
            };

            let _ = self.subscriptions.insert(
                id,
                Execution {
                    _cancel: cancel,
                    listener: if event_sender.is_closed() {
                        None
                    } else {
                        Some(event_sender)
                    },
                },
            );

            futures.push(Box::pin(future));
        }

        self.subscriptions.retain(|id, _| alive.contains(id));

        futures
    }

    /// Broadcasts an event to the subscriptions currently alive.
    ///
    /// A subscription's [`Recipe::stream`] always receives a stream of events
    /// as input. This stream can be used by some subscription to listen to
    /// shell events.
    ///
    /// This method publishes the given event to all the subscription streams
    /// currently open.
    ///
    /// A key or a button press always arrives, however far behind the
    /// subscription is. Only cursor moves and redraw requests are left out
    /// when it has many events to read.
    ///
    /// [`Recipe::stream`]: crate::subscription::Recipe::stream
    pub fn broadcast(&mut self, event: Event) {
        let is_superseded = is_superseded(&event);

        self.subscriptions
            .values()
            .filter_map(|connection| connection.listener.as_ref())
            .filter(|listener| !is_superseded || listener.len() < MAX_BACKLOG)
            .for_each(|listener| {
                if let Err(error) = listener.unbounded_send(event.clone()) {
                    log::warn!("Error sending event to subscription: {error:?}");
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::event::Status;
    use crate::core::{Point, keyboard, mouse, window};
    use crate::event;
    use crate::subscription;

    use futures::{FutureExt, StreamExt};

    fn typed(character: char) -> core::Event {
        let key = keyboard::Key::Character(character.to_string().into());

        core::Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::default(),
            text: Some(character.to_string().into()),
            repeat: false,
        })
    }

    fn received(events: impl Iterator<Item = core::Event>) -> Vec<core::Event> {
        let (sender, receiver) = mpsc::unbounded();
        let mut tracker = Tracker::new();
        let listener = event::listen_with(|event, _status, _window| Some(event));
        let executions = tracker.update(subscription::into_recipes(listener).into_iter(), sender);

        // The application is busy: nothing reads the events yet.
        for event in events {
            tracker.broadcast(Event::Interaction {
                window: window::Id::unique(),
                event,
                status: Status::Ignored,
            });
        }

        for execution in tracker.subscriptions.values_mut() {
            execution.listener = None;
        }

        for execution in executions {
            execution
                .now_or_never()
                .expect("every event is there to read");
        }

        receiver
            .collect()
            .now_or_never()
            .expect("every message is there to read")
    }

    #[test]
    fn every_key_typed_while_the_application_is_busy_arrives() {
        let text: Vec<_> = ('a'..='z').cycle().take(500).map(typed).collect();

        assert_eq!(received(text.clone().into_iter()), text);
    }

    #[test]
    fn cursor_moves_do_not_pile_up_while_the_application_is_busy() {
        let moves = (0..10_000).map(|x| {
            core::Event::Mouse(mouse::Event::CursorMoved {
                position: Point::new(x as f32, 0.0),
            })
        });

        let events = received(moves.chain([typed('a')]));

        assert_eq!(events.len(), MAX_BACKLOG + 1);
        assert_eq!(events.last(), Some(&typed('a')));
    }
}
