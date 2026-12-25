import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Toggle } from "@/design-system";
import { ChoiceRow } from "@/features/detail/ChoiceRow";
import { commands, type AudioSettingsView } from "@/lib/ipc";

async function ok<T>(p: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>) {
  const r = await p;
  if (r.status === "error") throw new Error(r.error);
  return r.data;
}

const KEY = ["audio-settings"];

/**
 * Appendix F, I17, in Settings, Playback: which of Windows' sound outputs the films play through (Windows' default
 * unless one is chosen), and passthrough, for a receiver that decodes Dolby and DTS itself. Applied to a film playing
 * now, and to every one after.
 */
export function SoundOutput() {
  const client = useQueryClient();
  const view = useQuery({ queryKey: KEY, queryFn: () => ok(commands.audioSettings()) });
  const save = useMutation({
    mutationFn: (next: { device: string | null; passthrough: boolean }) =>
      ok(commands.setAudioSettings(next.device, next.passthrough)),
    onMutate: (next) =>
      client.setQueryData<AudioSettingsView>(KEY, (v) => (v ? { ...v, device: next.device, passthrough: next.passthrough } : v)),
  });
  const v = view.data;
  if (!v) return null;
  return (
    <div className="mt-6">
      <ChoiceRow
        label="Sound"
        choices={[{ value: null, label: "Windows' default" }, ...v.outputs.map((o) => ({ value: o.id, label: o.name }))]}
        value={v.device && v.outputs.some((o) => o.id === v.device) ? v.device : null}
        onChange={(device) => save.mutate({ device, passthrough: v.passthrough })}
      />
      <div className="mt-4">
        <Toggle
          checked={v.passthrough}
          onChange={(passthrough) => save.mutate({ device: v.device, passthrough })}
          label="Pass surround sound to a receiver"
          description="Dolby and DTS go to an AV receiver untouched, over HDMI or optical, for it to decode. Leave off for speakers or headphones."
        />
      </div>
      {save.isError && (
        <p role="alert" className="mt-2 text-[13px] text-danger">
          The sound setting was not saved: {save.error.message}
        </p>
      )}
    </div>
  );
}
