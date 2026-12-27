import type { LaunchProps } from "@raycast/api";
import { Job, quick } from "./lib";

export default (props: LaunchProps<{ launchContext?: Job }>) => quick("jpg", props.launchContext);
