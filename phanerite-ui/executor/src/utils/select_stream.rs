use futures_lite::Stream;
use pin_project_lite::pin_project;
use std::{
    pin::Pin,
    task::{Context, Poll},
};

pin_project! {
    pub struct SelectStream<A, B> {
        #[pin]
        a: A,
        #[pin]
        b: B,
        poll_a_first: bool,
        a_done: bool,
        b_done: bool,
    }
}

impl<A, B> SelectStream<A, B> {
    pub fn new(a: A, b: B) -> Self {
        Self {
            a,
            b,
            poll_a_first: true,
            a_done: false,
            b_done: false,
        }
    }
}

impl<A, B> Stream for SelectStream<A, B>
where
    A: Stream,
    B: Stream<Item = A::Item>,
{
    type Item = A::Item;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let mut this = self.project();

        let poll_a_first = *this.poll_a_first;
        *this.poll_a_first = !poll_a_first;

        let poll_a = |a: Pin<&mut A>, done: &mut bool, cx: &mut Context<'_>| {
            if *done {
                return Poll::Ready(None);
            }

            match a.poll_next(cx) {
                Poll::Ready(None) => {
                    *done = true;
                    Poll::Ready(None)
                }
                other => other,
            }
        };

        let poll_b = |b: Pin<&mut B>, done: &mut bool, cx: &mut Context<'_>| {
            if *done {
                return Poll::Ready(None);
            }

            match b.poll_next(cx) {
                Poll::Ready(None) => {
                    *done = true;
                    Poll::Ready(None)
                }
                other => other,
            }
        };

        // Once one side yields an item, leave the other side untouched.
        let first = if poll_a_first {
            poll_a(this.a.as_mut(), this.a_done, cx)
        } else {
            poll_b(this.b.as_mut(), this.b_done, cx)
        };
        if let Poll::Ready(Some(item)) = first {
            return Poll::Ready(Some(item));
        }

        let second = if poll_a_first {
            poll_b(this.b.as_mut(), this.b_done, cx)
        } else {
            poll_a(this.a.as_mut(), this.a_done, cx)
        };
        match second {
            Poll::Ready(Some(item)) => Poll::Ready(Some(item)),
            _ if *this.a_done && *this.b_done => Poll::Ready(None),
            _ => Poll::Pending,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_lite::{StreamExt, future::block_on, stream};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use std::task::{Wake, Waker};

    #[test]
    fn simultaneous_ready_streams_keep_every_item_and_alternate() {
        block_on(async {
            let selected = SelectStream::new(stream::iter([1, 3, 5]), stream::iter([2, 4, 6]));
            assert_eq!(selected.collect::<Vec<_>>().await, [1, 2, 3, 4, 5, 6]);
        });
    }

    #[test]
    fn finished_stream_is_not_polled_again_and_other_stream_is_drained() {
        block_on(async {
            let mut polls = 0;
            let short = stream::poll_fn(move |_| {
                polls += 1;
                match polls {
                    1 => Poll::Ready(Some(1)),
                    2 => Poll::Ready(None),
                    _ => panic!("completed stream was polled again"),
                }
            });
            let mut selected = SelectStream::new(short, stream::iter([2, 3, 4, 5]));
            let mut items = Vec::new();
            while let Some(item) = selected.next().await {
                items.push(item);
            }
            assert_eq!(items, [1, 2, 3, 4, 5]);
            assert_eq!(selected.next().await, None);
            assert_eq!(selected.next().await, None);
        });
    }

    #[test]
    fn pending_stream_does_not_block_ready_stream_in_either_position() {
        block_on(async {
            let mut selected = SelectStream::new(stream::pending(), stream::iter([1, 2]));
            assert_eq!(selected.next().await, Some(1));
            assert_eq!(selected.next().await, Some(2));
            let mut selected = SelectStream::new(stream::iter([3, 4]), stream::pending());
            assert_eq!(selected.next().await, Some(3));
            assert_eq!(selected.next().await, Some(4));
        });
    }

    #[test]
    fn nested_selects_keep_every_item() {
        block_on(async {
            let selected = SelectStream::new(
                SelectStream::new(stream::iter([1, 2, 3]), stream::iter([4, 5, 6])),
                stream::iter([7, 8, 9]),
            );
            let mut items = selected.collect::<Vec<_>>().await;
            items.sort_unstable();
            assert_eq!(items, (1..=9).collect::<Vec<_>>());
        });
    }

    struct WakeCount(AtomicUsize);

    impl Wake for WakeCount {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn pinned_channels_wake_when_either_side_receives_and_finish_after_both_close() {
        let (tx_a, rx_a) = async_channel::unbounded();
        let (tx_b, rx_b) = async_channel::unbounded();
        let mut selected = std::pin::pin!(SelectStream::new(rx_a, rx_b));
        let wakes = Arc::new(WakeCount(AtomicUsize::new(0)));
        let waker = Waker::from(wakes.clone());
        let mut cx = Context::from_waker(&waker);

        assert_eq!(selected.as_mut().poll_next(&mut cx), Poll::Pending);
        tx_b.try_send(2).unwrap();
        assert!(wakes.0.load(Ordering::SeqCst) > 0);
        assert_eq!(selected.as_mut().poll_next(&mut cx), Poll::Ready(Some(2)));

        assert_eq!(selected.as_mut().poll_next(&mut cx), Poll::Pending);
        wakes.0.store(0, Ordering::SeqCst);
        tx_a.try_send(1).unwrap();
        assert!(wakes.0.load(Ordering::SeqCst) > 0);
        assert_eq!(selected.as_mut().poll_next(&mut cx), Poll::Ready(Some(1)));

        drop(tx_a);
        assert_eq!(selected.as_mut().poll_next(&mut cx), Poll::Pending);
        tx_b.try_send(3).unwrap();
        assert_eq!(selected.as_mut().poll_next(&mut cx), Poll::Ready(Some(3)));
        drop(tx_b);
        assert_eq!(selected.as_mut().poll_next(&mut cx), Poll::Ready(None));
        assert_eq!(selected.as_mut().poll_next(&mut cx), Poll::Ready(None));
    }
}
