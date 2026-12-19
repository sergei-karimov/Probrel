//! Persistent singly-linked list on `Rc` (plan-3 spec § 5.2): the machine's
//! environment, continuation and `List` values are all one of these, so
//! copying machine state is a handful of `Rc` clones.

use std::rc::Rc;

pub struct List<T> {
    head: Option<Rc<Node<T>>>,
}

struct Node<T> {
    value: T,
    tail: List<T>,
}

impl<T> List<T> {
    pub fn new() -> List<T> {
        List { head: None }
    }

    /// A new list with `value` in front; the original keeps its contents.
    pub fn push(&self, value: T) -> List<T> {
        List {
            head: Some(Rc::new(Node {
                value,
                tail: self.clone(),
            })),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.head.is_none()
    }

    pub fn head(&self) -> Option<&T> {
        self.head.as_ref().map(|n| &n.value)
    }

    pub fn tail(&self) -> Option<&List<T>> {
        self.head.as_ref().map(|n| &n.tail)
    }

    /// The k-th element from the front, which is what `Local(k)` means.
    pub fn get(&self, k: usize) -> Option<&T> {
        let mut list = self;
        for _ in 0..k {
            list = list.tail()?;
        }
        list.head()
    }

    /// O(n): only list primitives use it, never a machine transition.
    pub fn len(&self) -> usize {
        self.iter().count()
    }

    pub fn iter(&self) -> Iter<'_, T> {
        Iter { list: Some(self) }
    }

    /// Whether dropping this list frees its first node: there is one, and no
    /// other list shares it.
    pub(crate) fn owns_head(&self) -> bool {
        self.head
            .as_ref()
            .is_some_and(|node| Rc::strong_count(node) == 1)
    }

    /// Takes the first element out when no other list shares its node, and
    /// leaves the rest of the list here. `None` leaves the list as it was.
    ///
    /// This is one turn of the loop in `drop`, handed to a caller that has to
    /// look at each element before the next one goes.
    pub(crate) fn pop_owned(&mut self) -> Option<T> {
        let node = self.head.take()?;
        match Rc::try_unwrap(node) {
            Ok(Node { value, mut tail }) => {
                self.head = tail.head.take();
                Some(value)
            }
            Err(node) => {
                self.head = Some(node);
                None
            }
        }
    }
}

/// Cloning shares the nodes: the cost is one `Rc` clone.
impl<T> Clone for List<T> {
    fn clone(&self) -> List<T> {
        List {
            head: self.head.clone(),
        }
    }
}

impl<T> Default for List<T> {
    fn default() -> List<T> {
        List::new()
    }
}

/// Unlinks the nodes in a loop. The derived drop recurses once per element and
/// overflows the stack on a list of a hundred thousand.
impl<T> Drop for List<T> {
    fn drop(&mut self) {
        let mut next = self.head.take();
        while let Some(node) = next {
            match Rc::try_unwrap(node) {
                // The last owner: take the tail and keep unlinking.
                Ok(mut node) => next = node.tail.head.take(),
                // Someone else still owns the rest of the list.
                Err(_) => break,
            }
        }
    }
}

impl<T> FromIterator<T> for List<T> {
    /// The first item of the iterator ends up in front.
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> List<T> {
        let items: Vec<T> = iter.into_iter().collect();
        let mut list = List::new();
        for item in items.into_iter().rev() {
            list = list.push(item);
        }
        list
    }
}

pub struct Iter<'a, T> {
    list: Option<&'a List<T>>,
}

impl<T> Iter<'_, T> {
    /// Whether `next` would return an element.
    pub(crate) fn has_next(&self) -> bool {
        self.list.is_some_and(|list| !list.is_empty())
    }
}

impl<'a, T> Iterator for Iter<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<&'a T> {
        let node = self.list?.head.as_ref()?;
        self.list = Some(&node.tail);
        Some(&node.value)
    }
}

#[cfg(test)]
mod tests {
    use super::List;

    #[test]
    fn push_keeps_the_original_and_shares_the_tail() {
        let base: List<i32> = [2, 3].into_iter().collect();
        let a = base.push(1);
        let b = base.push(9);
        assert_eq!(a.iter().copied().collect::<Vec<_>>(), vec![1, 2, 3]);
        assert_eq!(b.iter().copied().collect::<Vec<_>>(), vec![9, 2, 3]);
        assert_eq!(base.iter().copied().collect::<Vec<_>>(), vec![2, 3]);
        assert_eq!(base.len(), 2);
    }

    #[test]
    fn get_counts_from_the_front() {
        let list: List<i32> = [10, 20, 30].into_iter().collect();
        assert_eq!(list.get(0), Some(&10));
        assert_eq!(list.get(2), Some(&30));
        assert_eq!(list.get(3), None);
        assert!(List::<i32>::new().is_empty());
    }

    /// A long list must not overflow the stack when it is dropped.
    #[test]
    fn dropping_a_long_list_does_not_recurse() {
        let mut list = List::new();
        for i in 0..200_000 {
            list = list.push(i);
        }
        assert_eq!(list.len(), 200_000);
        drop(list);
    }
}
