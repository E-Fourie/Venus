import { Action, ActionPanel, Icon, List } from "@raycast/api";
import { tinted } from "./lib";

export const Problem = ({ title, error, retry }: { title: string; error: Error; retry?: () => void }) => (
  <List.EmptyView
    icon={tinted(Icon.Finder)}
    title={title}
    description={error.message}
    actions={
      <ActionPanel>
        {retry && <Action title="Try Again" icon={Icon.ArrowClockwise} onAction={retry} />}
        <Action.OpenInBrowser title="Get the Venus App" url="https://github.com/E-Fourie/Venus/releases/latest" />
      </ActionPanel>
    }
  />
);
