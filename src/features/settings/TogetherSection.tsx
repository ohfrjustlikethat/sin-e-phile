import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Button, Input } from "@/design-system";
import { SETTINGS_KEY, useRoom, useRoomNow, useTogetherSettings } from "@/features/together";
import { commands } from "@/lib/ipc";
import { SETTINGS_HEADING } from "./heading";

/**
 * Settings → Network → Watch together (Phase 27, ADR-0071): the relay for two homes whose routers let nobody in. Most
 * people need none, and the app names none; whoever runs `sinephile-relay` on a machine others can reach writes it here.
 */
export function TogetherSection() {
  const client = useQueryClient();
  const settings = useTogetherSettings();
  const inRoom = useRoomNow() !== null;
  const [typed, setTyped] = useState<string | null>(null);
  const save = useMutation({
    mutationFn: async (address: string) => {
      const r = await commands.setTogetherRelay(address);
      if (r.status === "error") throw new Error(r.error);
    },
    onSuccess: () => {
      setTyped(null);
      void client.invalidateQueries({ queryKey: SETTINGS_KEY });
    },
  });
  const value = typed ?? settings.data?.relay ?? "";
  return (
    <section className="mb-9" aria-label="Watch together">
      <h2 className={SETTINGS_HEADING}>Watch together</h2>
      <p className="mb-4 text-xs leading-relaxed text-ink-faint">
        A room is reached through your own router, which is asked to let your friend in while it is open. Where a router will
        not, a relay you or your friend run can join the two. It cannot read what passes through it.
      </p>
      <form
        className="flex items-start gap-3"
        onSubmit={(e) => {
          e.preventDefault();
          save.mutate(value);
        }}
      >
        <Input
          label="Relay"
          placeholder="None"
          spellCheck={false}
          className="w-80"
          value={value}
          onChange={(e) => {
            setTyped(e.target.value);
            save.reset();
          }}
          {...(save.isError ? { error: save.error.message } : { hint: "A name and a port. Leave it empty to use none." })}
        />
        <Button type="submit" className="mt-5" disabled={typed === null || save.isPending}>
          Save
        </Button>
        {save.isSuccess && (
          <span className="mt-[31px] text-xs text-success" role="status">
            Saved.
          </span>
        )}
      </form>
      <Button variant="ghost" size="sm" className="mt-4 -ml-3" onClick={() => useRoom.getState().show()}>
        {inRoom ? "Your room" : "Open or join a room"}
      </Button>
    </section>
  );
}
