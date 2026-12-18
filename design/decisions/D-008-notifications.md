# D-008. Notifications

## Status
Accepted. It adds to D-007, which named a notification among the events of the central island and the section "notifications" without saying how they behave.

## Date
2026-12-18

## Question
Where a notification appears, what each urgency does, what do not disturb holds back, and what the history shows.

## Options
Three placements were compared on one live mockup with the same notifications:
- **A, from its own island:** the notifications island opens down into a card for about 5 s, a stack inside it, then goes back to the bell with a count.
- **B, through the centre:** the central island shows the sender and the first line for about 4 s, like its other events.
- **C, cards:** separate black cards under the bar at the end side, up to three, the rest waiting.

## Decision
- **All three are valid and a setting chooses one** (`bar.notifications`: `center`, `island`, `cards`). **The centre is the default.**
- **Through the centre:** a notification without actions takes the face of the central island for 4 s, one at a time and in order; it is not a passing event and is never dropped. A notification with actions expands the centre into its card with its text and buttons, pressed there; only the latest is shown that way, an earlier one stays in the history. It stays 6 s, the time stops while the pointer is over it, then the centre closes back to its face. A press on a button answers and closes the centre; the close button dismisses. An island the user opened himself is not taken over: the card waits until it closes.
- **Urgency, in every placement:** low never pops, it only counts. Normal pops, and under do not disturb it does not pop and goes to the history. Critical pops through do not disturb, opens the centre (or its card) and stays until it is answered.
- **The history** is the section of the notifications island: the bell with the count of what came since it was last opened, red while an urgent one is among them, a moon under do not disturb. The bell is a quiet module (D-006): it is on the bar only while something is unread, do not disturb is on, the history is open, or the stack of the island placement grows from it; meanwhile the history is reached from the centre and by commands (`rachi notify`). Inside: do not disturb at the top, the notifications grouped by program, each a card with its actions and a close button, the count and "clear all" at the bottom.
- **The card:** a bell in a circle of the program's colour (the same program, the same colour), the summary in bold with the program and the time muted beside it, the text, the actions as pills with the first one stressed; a critical card has a red tint and a red edge.

| Value | Size |
|---|---|
| on the face of the centre | 4 s |
| a card with actions in the centre | 6 s, paused under the pointer |
| a stack in the notifications island, cards under the bar | 5 s after the last one popped; with a critical one, until it is answered |
| a notification with actions at the daemon | until it is answered or dismissed, unless the sender asked for a time |
| cards under the bar | at most 3, the rest wait |
| a card under the bar | 384 px wide, corner 24 px |

## Rationale
The owner chose the centre as the default because a notification is then one more event of the island he already watches; the other two stay for those who want them. A card that waits for an island the user opened keeps the rule of D-007 that a press inside an island is never interrupted.

## Consequences
- A notification with actions does not expire by itself at the daemon (coordinator, 2026-12-18): a visible button always works. The 6 s of the centre card and the 5 s of a stack end only on the shell's side; the notification stays in the history with its buttons.
- The notification daemon runs in every session: the shell only draws what it holds, and the daemon works out the history, its groups, what is unread and what pops (`notify.view`), so the shell does no work over the list.
- 4 s, 5 s and 6 s are times of the notifications, not steps of the motion tokens.

## Open questions
- A bar without islands (`fixed`, `floating`) has neither a centre nor a notifications island; the shell uses the cards there for now. To be confirmed by the owner.
- The picture a program names for itself (an icon name or a file) is not drawn yet: the shell reads no files, and nothing resolves icon names for it.
- The card and the stack show on every output; only on the focused one when the compositor says which (later).
