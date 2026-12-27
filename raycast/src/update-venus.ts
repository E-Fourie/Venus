import { showHUD, showToast, Toast } from "@raycast/api";
import { venus } from "./lib";

export default async function Update() {
  const toast = await showToast({ style: Toast.Style.Animated, title: "Looking for a newer Venus…" });
  try {
    await showHUD((await venus(["update"])).trim());
  } catch (e) {
    toast.style = Toast.Style.Failure;
    toast.title = "Couldn't update Venus";
    toast.message = (e as Error).message;
  }
}
