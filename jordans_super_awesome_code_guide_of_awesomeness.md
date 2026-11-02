# Jordan's Super Awesome Code Guide of Awesomeness!

Hello, and welcome to my super awesome code guide of awesomeness. In this 
document I will outlined my thoughts on how to write less shitty code.

## Tenant 1: Honest Code Is Good Code

What does it mean for code to be honest? Consider the following:

```go
type UserUpdateRequest struct {
    Id string
    FirstName *string
    LastName *string
    DateOfBirth *string
}
```

This code is not honest:

- It lies to you about needing a pointer to a string. Why does it do this? 
    Likely because these fields are optional in the update request. But the 
    code does not tell you this because it's not honest.
- It tells you that it has received a `DateOfBirth`. What we don't know - is
    it parsed? In what format is it?

An honest version of that code is:

```go
type UserUpdateRequest struct {
    Id UUID
    FirstName Option[string]
    LastName Option[string]
    DateOfBirth Option[time.Date]
}
```

Hey, that's not bad! We can now tell, just by reading the above code, how to
use this type.

## Tenant 2: Code Comments == Bad Code

Code is not meant for computers, oddly enought. It's meant for us humans. To
read, to write, and to enjoy (ok maybe not that last part). But code comments
are not code. In fact, they have nothing to do with code. And this is why they
are bad. Imagine if you were writing prose and broke into C++. This is stupid
and you would rightly be tarred and feathered for it. So don't do that in code.
If you want to write prose this is not the place for you.

## Tenant 3: TTR (Time-To-Read) Maxxers Are Always Right

The following code:

```rs
impl ProcessingParams {
    fn find_average(&self, data: &[Datum]) -> f64 {
        let mut average = 0f64;
        for datum in data {
            let mut filtered = false
            for filterFn in params.filters {
                filtered = filterFn(&datum)
                if filtered {
                    break
                }
            }

            if !filtered {
                average += datum.Value
            }
        }

        return average / (data.len() as f64);
    }
}
```

Is not bad in its own right, however it's TTR is much higher than:

```go
impl ProcessingParams {
    fn find_average(&self, data: &[Datum]) -> f64 {
        data
            .filter(|datum| self.filters.all(|f| f(datum)))
            .sum()
        / (data.len() as f64)
    }
}
```

The TTR is greatly improved, and so is the amount of context needed to 
understand this code. TTR is largely a function of SLOC and SLOC dependence 
(highly dependent code is usually hard to read as you need to keep more 
context in your head at once). In the first example you needed to remember the
loop, second inner loop, the filtered variable, the filtering logic implemented
in the second loop, and the summing behavior found at the end. The second
implementation has much less context and reads almost as-if you're explaining
what it does (not how it works). In short, write what it does not how it works.
(Also did you spot the lie in these examples? They're dishonest!)

## Tenant 4: Complexity Bad
