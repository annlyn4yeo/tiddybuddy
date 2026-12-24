import { Button } from "./ui/Button";
import { Notice } from "./ui/Notice";

interface Props {
  title: string;
  task: { error: string; start: () => void };
  onClose: () => void;
}

/** A task that stopped: what happened, and two ways on. "Try again" only looks again, it never moves anything. */
export function TaskError({ title, task, onClose }: Props) {
  return (
    <Notice
      tone="problem"
      title={title}
      actions={
        <>
          <Button onClick={task.start}>Try again</Button>
          <Button variant="quiet" onClick={onClose}>
            Back to folder
          </Button>
        </>
      }
    >
      <p>{task.error}</p>
      <p className="text-muted">Anything that did move is in History, where you can undo it.</p>
    </Notice>
  );
}
