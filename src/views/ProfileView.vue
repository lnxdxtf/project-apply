<script setup lang="ts">
import { computed, nextTick, reactive, ref, watch } from 'vue';

import {
  clearProfile,
  importCvFromDialog,
  importCvFromText,
  saveProfile,
  state,
  timeAgo,
} from '../lib/store';
import type { Profile } from '../lib/types';
import AnimatedNumber from '../components/AnimatedNumber.vue';
import BarcodeMark from '../components/BarcodeMark.vue';

const draft = reactive<Profile>({
  source_filename: null,
  full_name: null,
  email: null,
  phone: null,
  links: [],
  skills: [],
  seniority: null,
  years_experience: null,
  languages: [],
  raw_text: '',
  updated_at: null,
});

const skillInput = ref('');
const pasteText = ref('');
const saving = ref(false);
const showPaste = ref(false);
const showRaw = ref(false);
const clearArmed = ref(false);
const autosave = ref<'idle' | 'saving' | 'saved'>('idle');
let clearTimer: ReturnType<typeof setTimeout> | null = null;
let saveTimer: ReturnType<typeof setTimeout> | null = null;
let hydrating = false;
let editVersion = 0;

function emptyDraft() {
  Object.assign(draft, {
    source_filename: null,
    full_name: null,
    email: null,
    phone: null,
    links: [],
    skills: [],
    seniority: null,
    years_experience: null,
    languages: [],
    raw_text: '',
    updated_at: null,
  });
}

async function clearResume() {
  if (!clearArmed.value) {
    clearArmed.value = true;
    if (clearTimer) clearTimeout(clearTimer);
    clearTimer = setTimeout(() => {
      clearArmed.value = false;
    }, 4000);
    return;
  }
  if (clearTimer) clearTimeout(clearTimer);
  clearArmed.value = false;
  await clearProfile();
  emptyDraft();
}

function syncDraft(source: Profile | null) {
  if (!source) return;
  hydrating = true;
  Object.assign(draft, source, {
    skills: [...source.skills],
    languages: [...source.languages],
    links: [...source.links],
  });
  void nextTick(() => {
    hydrating = false;
  });
}

watch(
  () => state.profile,
  (value) => {
    if (saving.value) return;
    if (value) syncDraft(value);
  },
  { immediate: true, deep: true }
);

const hasProfile = computed(() => !!state.profile);

const filled = computed(() => {
  const checks = [
    Boolean(draft.full_name),
    Boolean(draft.email),
    Boolean(draft.phone),
    draft.links.length > 0,
    Boolean(draft.seniority),
    draft.years_experience !== null,
    draft.languages.length > 0,
    draft.skills.length >= 1,
  ];
  return checks.filter(Boolean).length;
});

const signal = computed(() => Math.round((filled.value / 8) * 100));

const linksText = computed({
  get: () => draft.links.join(' · '),
  set: (value: string) =>
    (draft.links = value
      .split(/[,\n]/)
      .map((s) => s.trim())
      .filter(Boolean)),
});

const languagesText = computed({
  get: () => draft.languages.join(', '),
  set: (value: string) =>
    (draft.languages = value
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean)),
});

function removeSkill(skill: string) {
  const index = draft.skills.findIndex((s) => s.toLowerCase() === skill.toLowerCase());
  if (index >= 0) draft.skills.splice(index, 1);
}

function addSkill() {
  const value = skillInput.value.trim();
  // Ignore empty and one-letter entries (typos like "R" match almost any posting).
  if (value.length < 2) return;
  if (!draft.skills.some((skill) => skill.toLowerCase() === value.toLowerCase())) {
    draft.skills.push(value);
  }
  skillInput.value = '';
}

async function flushProfileSave() {
  if (!hasProfile.value) return;
  if (saving.value) {
    scheduleProfileSave();
    return;
  }
  const version = editVersion;
  const payload: Profile = {
    ...draft,
    skills: [...draft.skills],
    languages: [...draft.languages],
    links: [...draft.links],
  };
  saving.value = true;
  autosave.value = 'saving';
  await saveProfile(payload, { silent: true });
  saving.value = false;
  autosave.value = 'saved';
  if (state.profile?.updated_at) {
    hydrating = true;
    draft.updated_at = state.profile.updated_at;
    void nextTick(() => {
      hydrating = false;
    });
  }
  if (editVersion !== version) scheduleProfileSave();
}

function scheduleProfileSave() {
  if (!hasProfile.value || hydrating) return;
  if (saveTimer) clearTimeout(saveTimer);
  autosave.value = 'idle';
  saveTimer = setTimeout(() => {
    saveTimer = null;
    void flushProfileSave();
  }, 800);
}

watch(
  draft,
  () => {
    if (!hasProfile.value || hydrating) return;
    editVersion += 1;
    scheduleProfileSave();
  },
  { deep: true }
);

async function saveText() {
  const text = pasteText.value.trim();
  if (!text) return;
  await importCvFromText(text, 'pasted.txt');
  pasteText.value = '';
  showPaste.value = false;
}
</script>

<template>
  <section aria-label="Profile" data-testid="view-profile">
    <div class="flex items-end justify-between gap-8 border-b border-white/8 pb-[22px] max-[900px]:flex-col max-[900px]:items-start">
      <div>
        <div class="dk-eyebrow">OPERATOR RECORD // SHELL 02</div>
        <h1 class="dk-h1">PROFILE</h1>
        <p class="dk-sub" data-testid="profile-subtitle">
          PARSED LOCALLY · RUST · NO CLOUD<span v-if="draft.updated_at"> · UPDATED {{ timeAgo(draft.updated_at) }}</span>
        </p>
        <BarcodeMark seed="view:profile" testid="barcode" tone="text-white/15" class="mt-3" />
      </div>
      <div class="shrink-0 pb-1.5 text-right">
        <div class="dk-lbl">SIGNAL</div>
        <div class="font-mono text-[44px] font-bold leading-none tracking-[-0.03em] text-lime" data-testid="profile-signal">
          {{ hasProfile ? signal : 0 }}<span class="text-[13px] tracking-normal text-dim">%</span>
        </div>
      </div>
    </div>

    <div class="grid grid-cols-[minmax(0,1fr)_320px] items-start gap-7 pt-7 max-[1100px]:grid-cols-1">
      <div>
        <div class="dk-card">
          <div class="dk-card-h">
            IMPORT RESUME
            <span class="dk-chip">PDF · PASTED TEXT</span>
          </div>
          <div class="dk-card-b">
            <div class="border border-dashed border-white/18 bg-white/[0.014] px-8 py-[34px] text-center">
              <div
                class="text-[22px] font-extrabold uppercase leading-[1.05] tracking-[0.02em]"
                style="font-variation-settings: 'wdth' 72"
              >
                DROP PDF OR PASTE TEXT
              </div>
              <p class="mb-4 mt-2 font-mono text-[9.5px] uppercase tracking-[0.12em] text-dim">
                PARSED ON-DEVICE · NEVER UPLOADED · RUST ENGINE
              </p>
              <div class="flex flex-wrap justify-center gap-2">
                <button
                  type="button"
                  class="dk-btn dk-btn-primary"
                  data-testid="import-pdf"
                  :disabled="state.busy"
                  @click="importCvFromDialog"
                >
                  {{ state.busy ? 'PARSING…' : 'IMPORT PDF' }}
                </button>
                <button type="button" class="dk-btn" data-testid="toggle-paste" @click="showPaste = !showPaste">
                  {{ showPaste ? 'HIDE TEXT' : 'PASTE TEXT' }}
                </button>
              </div>
            </div>

            <div v-if="showPaste" class="mt-4 border border-white/8 p-4" data-testid="paste-panel">
              <label class="dk-lbl mb-2 block" for="paste-cv">RESUME TEXT</label>
              <textarea
                id="paste-cv"
                v-model="pasteText"
                rows="9"
                class="dk-input resize-y leading-relaxed"
                data-testid="paste-input"
                placeholder="PASTE YOUR RESUME TEXT HERE…"
              ></textarea>
              <div class="mt-3 flex justify-end">
                <button
                  type="button"
                  class="dk-btn dk-btn-primary"
                  data-testid="save-pasted-text"
                  :disabled="!pasteText.trim() || state.busy"
                  @click="saveText"
                >
                  SAVE TEXT
                </button>
              </div>
            </div>
          </div>
        </div>

        <template v-if="hasProfile">
          <div class="mt-5 grid grid-cols-2 border border-white/8 bg-white/8 max-[900px]:grid-cols-1" style="gap: 1px">
            <label class="bg-surface px-3.5 py-3">
              <span class="dk-lbl">NAME</span>
              <input v-model="draft.full_name" class="mt-1 w-full border-0 bg-transparent p-0 text-[13px] outline-none" placeholder="—" data-testid="profile-name" />
            </label>
            <label class="bg-surface px-3.5 py-3">
              <span class="dk-lbl">EMAIL</span>
              <input v-model="draft.email" class="mt-1 w-full border-0 bg-transparent p-0 text-[13px] outline-none" placeholder="—" data-testid="profile-email" />
            </label>
            <label class="bg-surface px-3.5 py-3">
              <span class="dk-lbl">PHONE</span>
              <input v-model="draft.phone" class="mt-1 w-full border-0 bg-transparent p-0 text-[13px] outline-none" placeholder="—" />
            </label>
            <label class="bg-surface px-3.5 py-3">
              <span class="dk-lbl">LINKS</span>
              <input v-model="linksText" class="mt-1 w-full border-0 bg-transparent p-0 font-mono text-[11px] outline-none" placeholder="—" />
            </label>
            <label class="bg-surface px-3.5 py-3">
              <span class="dk-lbl">SENIORITY</span>
              <div class="relative mt-1">
                <select v-model="draft.seniority" class="w-full appearance-none border-0 bg-transparent p-0 pr-4 text-[13px] outline-none" data-testid="profile-seniority">
                  <option :value="null">—</option>
                  <option value="junior">Junior</option>
                  <option value="mid">Mid</option>
                  <option value="senior">Senior</option>
                  <option value="lead">Lead</option>
                  <option value="staff">Staff / Principal</option>
                </select>
                <span class="pointer-events-none absolute right-0 top-1/2 -translate-y-1/2 text-[9px] leading-none text-dim" aria-hidden="true">▼</span>
              </div>
            </label>
            <label class="bg-surface px-3.5 py-3">
              <span class="dk-lbl">EXPERIENCE</span>
              <input v-model.number="draft.years_experience" type="number" min="0" max="60" step="0.5" class="mt-1 w-full border-0 bg-transparent p-0 font-mono text-[13px] outline-none" placeholder="—" data-testid="profile-years" />
            </label>
            <label class="bg-surface px-3.5 py-3">
              <span class="dk-lbl">LANGUAGES</span>
              <input v-model="languagesText" class="mt-1 w-full border-0 bg-transparent p-0 text-[13px] outline-none" placeholder="—" data-testid="profile-languages" />
            </label>
            <div class="bg-surface px-3.5 py-3">
              <span class="dk-lbl">SOURCE</span>
              <b class="mt-1 block truncate font-mono text-[11px] font-normal" :title="draft.source_filename ?? ''">{{
                draft.source_filename ?? '—'
              }}</b>
            </div>
          </div>

          <div class="dk-card mt-5">
            <div class="dk-card-h">
              DETECTED SKILLS
              <span class="dk-chip dk-chip-lime" data-testid="skills-counter"><AnimatedNumber :value="draft.skills.length" /> SKILLS</span>
            </div>
            <div class="dk-card-b">
              <p v-if="!draft.skills.length" class="m-0 font-mono text-[10px] uppercase tracking-[0.06em] text-dim">
                NO SKILLS FOUND IN THE CV — ADD MANUALLY OR IMPORT A CV WITH A SKILLS SECTION
              </p>
              <div v-else class="flex flex-wrap gap-1.5" data-testid="skills-detected">
                <button
                  v-for="skill in draft.skills"
                  :key="skill"
                  type="button"
                  class="dk-chip dk-chip-lime"
                  :data-testid="`skill-remove-${skill.toLowerCase()}`"
                  :title="`Remove ${skill}`"
                  @click="removeSkill(skill)"
                >
                  {{ skill }} ×
                </button>
              </div>

              <div class="mt-4 flex gap-2">
                <input
                  v-model="skillInput"
                  class="dk-input"
                  placeholder="ADD SKILL…"
                  data-testid="skill-input"
                  @keyup.enter="addSkill"
                />
                <button type="button" class="dk-btn" data-testid="skill-add" @click="addSkill">ADD</button>
              </div>
            </div>
          </div>

          <div class="dk-card mt-5">
            <div class="dk-card-h">
              RAW TEXT
              <button type="button" class="dk-chip cursor-pointer" data-testid="toggle-raw" @click="showRaw = !showRaw">
                {{ showRaw ? 'HIDE' : 'SHOW' }}
              </button>
            </div>
            <div v-if="showRaw" class="dk-card-b">
              <pre class="whitespace-pre-wrap border border-white/8 bg-[#040405] p-[18px] font-mono text-[11px] leading-[1.75] text-[#B9B9C0]" data-testid="raw-text">{{ draft.raw_text }}</pre>
            </div>
          </div>
        </template>

        <div v-else class="mt-5 border border-dashed border-white/18 px-6 py-10 text-center">
          <p class="font-mono text-[11px] uppercase tracking-[0.1em] text-muted">
            NO RESUME YET — IMPORT A PDF IN THE DESKTOP APP OR PASTE THE TEXT ABOVE
          </p>
        </div>
      </div>

      <aside class="max-[1100px]:mt-2">
        <div class="dk-card">
          <div class="dk-card-h">SIGNAL STRENGTH</div>
          <div class="dk-card-b">
            <div class="font-mono text-[46px] font-bold leading-none text-lime">
              {{ hasProfile ? signal : 0 }}<span class="text-[14px] text-dim">%</span>
            </div>
            <div class="my-3.5 flex gap-[3px]" aria-hidden="true">
              <i v-for="n in 8" :key="n" class="h-1 flex-1" :class="n <= filled ? 'bg-lime' : 'bg-white/12'"></i>
            </div>
            <div class="dk-kv"><span>FIELDS</span><b>{{ filled }}/8</b></div>
            <div class="dk-kv"><span>SKILL TAGS</span><b><AnimatedNumber :value="draft.skills.length" /></b></div>
            <div class="dk-kv"><span>CONTACTABLE</span><b :class="draft.email ? 'text-lime' : 'text-err'">{{ draft.email ? 'YES' : 'NO' }}</b></div>
            <div class="dk-kv"><span>PARSE ENGINE</span><b>{{ hasProfile ? 'RUST LOCAL' : '—' }}</b></div>
            <div class="dk-kv"><span>LAST IMPORT</span><b>{{ draft.updated_at ? timeAgo(draft.updated_at) : '—' }}</b></div>
          </div>
        </div>

        <div class="dk-card mt-5">
          <div class="dk-card-h">ACTIONS</div>
          <div class="dk-card-b flex flex-wrap items-center gap-2">
            <span
              class="font-mono text-[9.5px] uppercase tracking-[0.12em]"
              :class="autosave === 'saving' ? 'text-blue' : autosave === 'saved' ? 'text-lime' : 'text-dim'"
              data-testid="profile-autosave"
            >
              {{ autosave === 'saving' ? 'SAVING…' : autosave === 'saved' ? 'SAVED' : 'AUTO-SAVE' }}
            </span>
            <button type="button" class="dk-btn" data-testid="profile-reimport" :disabled="state.busy" @click="importCvFromDialog">
              RE-IMPORT
            </button>
            <button type="button" class="dk-btn dk-btn-danger" data-testid="profile-clear" :disabled="!hasProfile" @click="clearResume">
              {{ clearArmed ? 'CONFIRM CLEAR' : 'CLEAR RESUME' }}
            </button>
            <button type="button" class="dk-btn dk-btn-danger" :disabled="!hasProfile" @click="syncDraft(state.profile)">
              RESET EDITS
            </button>
          </div>
        </div>
      </aside>
    </div>
  </section>
</template>
