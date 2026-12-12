<template>
  <MainLayout>
    <div v-if="state.loading"><CLoader /></div>
    <div v-else-if="state.error">
      Failed!
      <br />
      <span class="break-words font-mono">{{ state.error }}</span>
    </div>
    <div v-else class="flex flex-col gap-6">
      <Heading>Connections</Heading>
      <div class="flex flex-wrap">
        <div
          class="flex flex-col items-center justify-center gap-4 bg-gray-350 p-4 rounded-lg border border-gray-900 border-opacity-30 text-red"
        >
          <SpotifyIcon class="h-14 w-auto" />
          <div v-if="state.value.spotify" class="flex flex-col gap-3 max-w-lg items-stretch">
            <span class="self-center">Authorized</span>
            <div class="mx-1 my-3 text-white flex flex-col gap-2">
              <h4 class="font-serif text-xl mb-1 border-b border-white border-opacity-30">Settings</h4>
              <CSwitch
                v-model="state.value.spotify.only_while_live"
                label="Require active livestream"
                @update:model-value="sendSpotifySettings"
              />
              <CSwitch
                v-model="state.value.spotify.allow_commands"
                label="Allow chat commands (respects live setting)"
                @update:model-value="sendSpotifySettings"
              />
              <CSwitch
                v-model="state.value.spotify.allow_song_alias"
                :disabled="!state.value.spotify.allow_commands"
                label="Allow !song as alias for ::spotify info"
                @update:model-value="sendSpotifySettings"
              />
            </div>
            <div class="mx-1 my-3 text-white flex flex-col gap-2">
              <h4 class="font-serif text-xl mb-1 border-b border-white border-opacity-30">Queue Command</h4>
              <p class="text-sm text-gray-300">
                Choose which chat roles can run
                <code class="font-mono text-[90%] bg-gray-250 rounded-sm px-1.5 py-0.5">::spotify queue</code>.
                Broadcasters and editors are always allowed when commands are enabled.
              </p>
              <CSwitch
                v-model="state.value.spotify.queue_settings.roles.moderators"
                :disabled="!state.value.spotify.allow_commands"
                label="Moderators"
                @update:model-value="sendSpotifySettings"
              />
              <CSwitch
                v-model="state.value.spotify.queue_settings.roles.vips"
                :disabled="!state.value.spotify.allow_commands"
                label="VIPs"
                @update:model-value="sendSpotifySettings"
              />
              <CSwitch
                v-model="state.value.spotify.queue_settings.roles.subscribers"
                :disabled="!state.value.spotify.allow_commands"
                label="Subscribers"
                @update:model-value="sendSpotifySettings"
              />
              <CSwitch
                v-model="state.value.spotify.queue_settings.roles.non_subscribers"
                :disabled="!state.value.spotify.allow_commands"
                label="Non-subscribers"
                @update:model-value="sendSpotifySettings"
              />
              <CSwitch
                v-model="state.value.spotify.queue_settings.allow_explicit"
                :disabled="!state.value.spotify.allow_commands"
                label="Allow explicit tracks"
                @update:model-value="sendSpotifySettings"
              />
              <div class="grid grid-cols-2 gap-2 mt-1">
                <NumberField
                  v-model="state.value.spotify.queue_settings.user_cooldown_secs"
                  :disabled="!state.value.spotify.allow_commands"
                  label="User cooldown (s)"
                  :min="0"
                  :max="86400"
                  @update:model-value="sendSpotifySettingsDebounced"
                />
                <NumberField
                  v-model="state.value.spotify.queue_settings.channel_cooldown_secs"
                  :disabled="!state.value.spotify.allow_commands"
                  label="Channel cooldown (s)"
                  :min="0"
                  :max="86400"
                  @update:model-value="sendSpotifySettingsDebounced"
                />
              </div>
              <span v-if="saveError" class="text-sm text-red font-mono break-words">
                Failed to save settings: {{ saveError }}
              </span>
            </div>
            <div class="mx-1 my-3 text-white flex flex-col flex-shrink gap-2">
              <h4 class="font-serif text-xl mb-1 border-b border-white border-opacity-30">Commands</h4>
              <ul>
                <li>
                  <code class="font-mono text-wrap text-[90%] bg-gray-250 rounded-sm px-2 py-1">::spotify info</code>
                  <template v-if="state.value.spotify.allow_commands && state.value.spotify.allow_song_alias">
                    / <code class="font-mono text-wrap text-[90%] bg-gray-250 rounded-sm px-2 py-1">!song</code>
                  </template>
                  Replies with the current song and queue length. Available to any user.
                </li>
                <li>
                  <code class="font-mono text-wrap text-[90%] bg-gray-250 rounded-sm px-2 py-1">::spotify skip</code>
                  Skips the current song. Available to the broadcaster and editors.
                </li>
                <li>
                  <code class="font-mono text-wrap text-[90%] bg-gray-250 rounded-sm px-2 py-1">
                    ::spotify queue &lt;track/url&gt;
                  </code>
                  Queues a song. Available to broadcaster, editors, and selected chat roles (requires stream to be
                  live).
                </li>
              </ul>
            </div>
            <OutlinedButton @click="revokeSpotifyAuth">Revoke</OutlinedButton>
          </div>
          <CButton v-else :href="spotifyUrl.value ?? ''" :disabled="!!(spotifyUrl.loading || spotifyUrl.error)">
            Authorize
          </CButton>
        </div>
      </div>
    </div>
  </MainLayout>
</template>

<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue';
import CLoader from '../components/core/CLoader.vue';
import CButton from '../components/core/CButton.vue';
import SpotifyIcon from '../components/icons/SpotifyIcon.vue';
import { useApi } from '../api/plugin';
import { asyncState, tryAsync } from '../async-state';
import { Connections } from '../api/types';
import Heading from '../components/core/Heading.vue';
import OutlinedButton from '../components/core/OutlinedButton.vue';
import CSwitch from '../components/core/CSwitch.vue';
import NumberField from '../components/core/NumberField.vue';
import MainLayout from '../components/MainLayout.vue';

const api = useApi();
const { state } = asyncState<Connections>({ spotify: undefined });
const saveError = ref<Error | null>(null);
const { state: spotifyUrl } = asyncState<string | null>(null);
let saveTimer: ReturnType<typeof setTimeout> | undefined;

watch(
  () => state.value,
  state => {
    if (!state.spotify) {
      tryAsync(async url => {
        url.value = await api.getSpotifyUrl();
      }, spotifyUrl);
    }
  },
);

onMounted(() => {
  tryAsync(async state => {
    state.value = await api.getConnections();
  }, state);
});

onBeforeUnmount(() => {
  if (saveTimer !== undefined) {
    clearTimeout(saveTimer);
  }
});

const revokeSpotifyAuth = () =>
  tryAsync(async state => {
    await api.removeConnection('spotify');
    state.value = await api.getConnections();
  }, state);

const sendSpotifySettings = async () => {
  if (saveTimer !== undefined) {
    clearTimeout(saveTimer);
    saveTimer = undefined;
  }
  if (!state.value.spotify) {
    return;
  }
  try {
    saveError.value = null;
    await api.updateSpotifySettings(state.value.spotify);
  } catch (e) {
    saveError.value = e instanceof Error ? e : new Error('unknown error');
  }
};

const sendSpotifySettingsDebounced = () => {
  if (saveTimer !== undefined) {
    clearTimeout(saveTimer);
  }
  saveTimer = setTimeout(() => {
    saveTimer = undefined;
    sendSpotifySettings();
  }, 400);
};
</script>
