# Logic

Evergreen is a Systems programming language which integrates with a formal
logic solver.

## Facts

Evergreen allows the programmer to introduce scoped facts about their code
which the compiler must prove in order to continue compilation. For instance,
take the source code for the `Rc` type:

```evg
use std::alloc::Allocator;
use std::alloc::Global;

pub type RcPayload<T> = struct {
    data: T;
    count: usize;
};

pub opaque type Rc<T, A = Global> = struct {
    alloc: A;
    payload: shared(*RcPayload<T>, allocator: ideal self.alloc)
        where fact count_is_accurate = self.count == share_count(self);
} where Self is NonCopiable;

impl<T> Rc<T, Global> {
    pub fn new(t: T) -> Self {
        Self::new_in(Global::get(), t)
    }
}

impl<T, A: Allocator> Rc<T, A> {
    pub fn new_in(alloc: A, t: T) -> Self {
        Self {alloc: alloc, payload: alloc.make_shared(RcPayload {data: t, count: 1})}
    }

    pub mut method& clone() -> Self
        ensures if old(self.payload.count) == usize::MAX { panic } else { result.payload == self.payload }
    {
        update self.payload.count_is_accurate with {
            self.payload.count == old(self.payload.count) + 1;
            share_count(self.payload) == old(share_count(self.payload)) + 1;
        } by {
            if self.payload.count == usize::MAX {
                panic();
            }
            self.payload.count = self.payload.count + 1;
            Self {alloc: self.alloc, payload: self.payload}
        }
    }

    pub method& get() -> &T {
        &self.payload.data
    }
}
```

Here we get a very good idea of how evergreen understands facts. Facts can be
attached to data, as we see with the `update` clause calling out 
`count_is_accurate` on a specific `Rc.payload`.

## Proof



## Induction

In code, proving by induction is the most powerful method for proving facts.
We see this in the above `Rc` example with the update statement.
