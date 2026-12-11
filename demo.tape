# Betamax tape for étudier — a short walkthrough: home, a mixed study session,
# both recall modes, browse, stats and a theme switch.
# Render with: betamax run demo.tape

Output demo.gif

Require etudier

Set Shell "zsh"
Set FontSize 18
Set Width 1200
Set Height 760
Set Padding 20
Set TypingSpeed 80ms
Set WaitTimeout 5s

# A throwaway database so the demo never touches real progress.
Type "etudier --db /tmp/etudier-demo.db"
Enter
Sleep 2s

# Walk the chapter list, then cram Nationalism in India.
Type "jjj"
Sleep 1s
Type ":cram hist 2"
Enter
Sleep 2.5s

# Flip mode: think, reveal, grade Good.
Type ":mode flip"
Enter
Sleep 1.5s
Space
Sleep 2.5s
Type "3"
Sleep 2s

# Objective cards grade themselves: answer, read the feedback, continue.
Type "b"
Sleep 2.5s
Enter
Sleep 2s

# Type mode: write an answer and compare it with the key points.
Tab
Sleep 1s
Type "Chauri Chaura violence; movement turning violent"
Sleep 1s
Enter
Sleep 3s
Type "3"
Sleep 2s

Escape
Sleep 2s
Enter
Sleep 1.5s

# Browse every Economics sample-paper MCQ.
Type ":browse eco kind:mcq origin:sample"
Enter
Sleep 2s
Type "jj"
Sleep 2s
Type "h"
Sleep 1s

# Stats, then the light theme.
Type "s"
Sleep 2.5s
Type "h"
Type ":theme paper"
Enter
Sleep 2.5s
Type ":theme default"
Enter
Sleep 1s

Type "q"
Sleep 500ms
