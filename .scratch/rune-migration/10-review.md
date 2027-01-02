# 10 Review

Stage 4, alongside the emulator pass. Worktree `rune-review`, branch `rune-review`. Read-only but for `notes/review.md`.

You didn't write this code. Compare the finished app with the old one, file by file, and look for what is missing, different or wrong.

1. **Parity**: for each old source file, list every behaviour (branches, disabled states, error texts, edge cases) and find it in the new code
   and in a test or scene. Don't trust the notes or the Status column.
2. **Correctness**: threads and locks (UI thread blocked, lock held across a wait, a recording depending on frames), JNI (class loading,
   exceptions, activity recreated), data loss (journal, stop, restore, delete), subscriptions and tasks that outlive or die with a screen.
3. **Rules** of `00-shared.md`: rebuilds per fix, colours outside the theme, texts outside `t!`, metrics computed in the UI, the Rune pin, data
   compatibility, signing secrets.
4. **Size and clarity**: duplicated helpers across screens, unused code, comments that say nothing, anything that could be markedly shorter.

Snap all scenes and look at them. Report findings most severe first: file and line, what happens, how to reproduce, suggested fix; mark each
`confirmed` (you ran it) or `suspected`. No style nits.
