// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { Button } from "@/shared/ui/button";
import { Dialog } from "@/shared/ui/dialog";

export interface Question {
  title: string;
  text: string;
  action: string;
  run: () => Promise<void>;
}

export function ConfirmDialog({ question, onClose }: { question: Question; onClose: () => void }) {
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      title={question.title}
      className="w-[min(460px,92vw)]"
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="destructive"
            onClick={() => {
              onClose();
              void question.run();
            }}
          >
            {question.action}
          </Button>
        </>
      }
    >
      <p className="text-[13px] leading-relaxed break-words text-text-2">{question.text}</p>
    </Dialog>
  );
}
