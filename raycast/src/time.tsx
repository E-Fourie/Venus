import { useState } from "react";
import { Action, ActionPanel, Icon, List } from "@raycast/api";
import { usePromise } from "@raycast/utils";
import { tinted, venus } from "./lib";

interface Row { place: string; zone: string; time: string; date: string; offset: string; short: string; days: number; iso: string }
interface Answer { from: Row; to: Row[]; note: string | null; unix: number; utc: string }

export default function Time() {
  const [text, setText] = useState("");
  // The answer or what's wrong with it: half-typed times are normal, so they're not errors
  const { data, isLoading } = usePromise(
    (t: string) => venus(["time", "--all", "--json", "--", t.trim() || "now"]).then((o) => ({ answer: JSON.parse(o) as Answer, why: "" }), (e: Error) => ({ answer: null, why: e.message })),
    [text],
  );
  const a = data?.answer;
  const all = a ? [a.from, ...a.to].map((x) => `${x.place}: ${x.time} ${x.date}`).join("\n") : "";
  const row = (r: Row, first = false) => {
    const said = `${r.time} ${r.date} (${r.place})`;
    return (
      <List.Item
        key={(first ? "from " : "") + r.zone}
        title={r.time}
        subtitle={r.place}
        icon={tinted(first ? Icon.Pin : Icon.Clock)}
        accessories={[...(r.days ? [{ tag: r.days > 0 ? `+${r.days} day${r.days > 1 ? "s" : ""}` : `−${-r.days} day${r.days < -1 ? "s" : ""}` }] : []), { text: r.date }, { text: r.short || r.offset, tooltip: r.offset }]}
        actions={
          <ActionPanel>
            <Action.CopyToClipboard title="Copy Time" content={said} />
            <Action.Paste title="Paste Time" content={said} />
            <Action.CopyToClipboard title="Copy All Places" content={all} shortcut={{ modifiers: ["cmd", "shift"], key: "c" }} />
            <Action.CopyToClipboard title="Copy as ISO 8601" content={r.iso} />
            <Action.CopyToClipboard title="Copy as Unix Time" content={String(a?.unix)} />
          </ActionPanel>
        }
      />
    );
  };
  return (
    <List isLoading={isLoading} onSearchTextChange={setText} filtering={false} searchBarPlaceholder="3pm Friday Sydney to London, or 9am tomorrow New York">
      <List.EmptyView icon={tinted(Icon.Clock)} title={data?.why || "Type a time"} description="For example: 3pm Friday Sydney to London" />
      {a && <List.Section title={text.trim() ? "The time you typed" : "Now"} subtitle={a.note ?? undefined}>{row(a.from, true)}</List.Section>}
      {a && <List.Section title="Elsewhere">{a.to.map((r) => row(r))}</List.Section>}
    </List>
  );
}
