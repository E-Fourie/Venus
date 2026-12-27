import { useState } from "react";
import { Action, ActionPanel, Clipboard, getSelectedText, Icon, List } from "@raycast/api";
import { usePromise } from "@raycast/utils";
import { tinted, venus } from "./lib";
import { Problem } from "./problem";

export default function Case() {
  const [typed, setTyped] = useState("");
  const start = usePromise(async () => (await getSelectedText().catch(() => "")) || (await Clipboard.readText()) || "");
  const text = typed || start.data || "";
  const styles = usePromise(async (t: string): Promise<{ id: string; name: string; text: string }[]> => (t.trim() ? JSON.parse(await venus(["case", "all"], t)) : []), [text], { onError: () => {} });
  return (
    <List isLoading={start.isLoading || styles.isLoading} onSearchTextChange={setTyped} filtering={false} throttle isShowingDetail={text.length > 60} searchBarPlaceholder="Uses what you've selected or copied, or type here">
      {styles.error ? (
        <Problem title="Couldn't change that" error={styles.error} retry={styles.revalidate} />
      ) : (
        <List.EmptyView icon={tinted(Icon.Text)} title="No text yet" description="Select or copy some text first, or type it above" />
      )}
      {(text.trim() ? (styles.data ?? []) : []).map((s) => (
        <List.Item
          key={s.id}
          title={text.length > 60 ? s.name : s.text.replace(/\n/g, " ⏎ ")}
          icon={tinted(Icon.Text)}
          accessories={text.length > 60 ? [] : [{ text: s.name }]}
          detail={<List.Item.Detail markdown={"```\n" + s.text.replace(/```/g, "'''") + "\n```"} />}
          actions={
            <ActionPanel>
              <Action.Paste content={s.text} />
              <Action.CopyToClipboard content={s.text} />
            </ActionPanel>
          }
        />
      ))}
    </List>
  );
}
