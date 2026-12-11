# To do

A list of the things you mean to do. Write one down, tick it when it is
done, and remove it when you no longer need it.

## What it does

- **Add** an item in a few words.
- **Tick** it when it is done. It stays in the list, crossed off, until you
  remove it.
- **Remove** what you no longer need.

Each change is sent to the network and shown once it is in a block, so the
list you see is the list that is stored. Open the app on another device
and it is the same list.

## Your list is yours

Nobody else can read your list or change it. The app's service has no way
to name another account's items, and its query answers only the account
whose list it is.

## Also in the terminal

The same list works from a terminal:

```
clpsi todo add "Buy milk"
clpsi todo list
```

## For developers

To do is the psibase tutorial app. It has one example of each kind of code
an app can have, and every source file explains what it is and why it
exists. Read it, run it, and make it yours:
[the source](https://github.com/gofractally/psibase/tree/main/examples/todo).
