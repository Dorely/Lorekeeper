---
name: coordinator
description: "Coordinate independent tasks when delegation is requested or appropriate and allowed."
---

# Coordinating a change

Follow the repository's [AGENTS.md](../../../AGENTS.md). Direct work is fine.
Use delegation only within the user's instructions and host permissions.
Local preferences cannot grant permission to run live checks or publish.

- Delegate a bounded question or change with a clear contract, relevant paths,
  expected evidence and a stopping point. Keep concurrent edits disjoint.
- Choose from the available workers by task. Use a scout for investigation or
  requested checks, a coder for implementation, and a deeper review where the
  risk warrants it. Workers return blockers to the coordinator. Preserve
  the configured roster. Adding free-tier workers requires user approval.
- Check for partial work before reassigning a task. Review the combined diff,
  resolve integration issues and verify the final state. The coordinator owns
  the clean checkout check, commits, pushes and final report.
