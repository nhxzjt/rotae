import { invoke } from '@tauri-apps/api/core';
import { relaunch } from '@tauri-apps/plugin-process';

const pause = (ms) => new Promise((done) => setTimeout(done, ms));

export async function installWhenIdle(update, say) {
  say(`Installing ${update.version}…`);
  await update.download();
  while (await invoke('jobs_left')) {
    say('Waiting for the running action to finish…');
    await pause(1000);
  }
  say(`Installing ${update.version}…`);
  await update.install();
  await relaunch();
}
