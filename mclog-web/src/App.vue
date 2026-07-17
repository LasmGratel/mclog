<script setup lang="ts">
import { ref, computed, onMounted, watch } from 'vue'

interface SearchHit {
  timestamp: string
  server_name?: string
  player: string
  message: string
  score: number
}

interface SearchResponse {
  total: number
  page: number
  per_page: number
  results: SearchHit[]
}

interface PlayerCount {
  player: string
  count: number
}

type SearchSort = 'relevance' | 'time_desc' | 'time_asc'

// ---- state ----
const activeTab = ref<'search' | 'leaderboard'>('search')

const searchQuery = ref('')
const searchSort = ref<SearchSort>('relevance')
const searchResults = ref<SearchHit[]>([])
const searchTotal = ref(0)
const searchPage = ref(1)
const searchPerPage = 20
const searchLoading = ref(false)
const searchError = ref('')
const hasSearched = ref(false)

const leaderboard = ref<PlayerCount[]>([])
const leaderboardLimit = ref(50)
const leaderboardLoading = ref(false)
const leaderboardError = ref('')

// ---- computed ----
const totalPages = computed(() => Math.ceil(searchTotal.value / searchPerPage))

const pageWindow = computed(() => {
  const cur = searchPage.value
  const total = totalPages.value
  const pages: (number | '…')[] = []
  if (total <= 7) {
    for (let i = 1; i <= total; i++) pages.push(i)
  } else {
    pages.push(1)
    if (cur > 3) pages.push('…')
    for (let i = Math.max(2, cur - 1); i <= Math.min(total - 1, cur + 1); i++) pages.push(i)
    if (cur < total - 2) pages.push('…')
    pages.push(total)
  }
  return pages
})

// ---- actions ----
async function doSearch(page = 1) {
  if (!searchQuery.value.trim()) return
  searchLoading.value = true
  searchError.value = ''
  try {
    const params = new URLSearchParams({
      q: searchQuery.value,
      page: String(page),
      per_page: String(searchPerPage),
      sort: searchSort.value,
    })
    const res = await fetch(`/api/search?${params}`)
    if (!res.ok) throw new Error(`HTTP ${res.status}`)
    const data: SearchResponse = await res.json()
    searchResults.value = data.results
    searchTotal.value = data.total
    searchPage.value = data.page
    hasSearched.value = true
  } catch (e) {
    searchError.value = String(e)
  } finally {
    searchLoading.value = false
  }
}

function onSearchKeydown(e: KeyboardEvent) {
  if (e.key === 'Enter') doSearch(1)
}

function onSearchSortChange() {
  if (hasSearched.value && searchQuery.value.trim()) doSearch(1)
}

async function fetchLeaderboard() {
  leaderboardLoading.value = true
  leaderboardError.value = ''
  try {
    const res = await fetch(`/api/leaderboard?limit=${leaderboardLimit.value}`)
    if (!res.ok) throw new Error(`HTTP ${res.status}`)
    leaderboard.value = await res.json()
  } catch (e) {
    leaderboardError.value = String(e)
  } finally {
    leaderboardLoading.value = false
  }
}

onMounted(fetchLeaderboard)

watch(activeTab, (tab) => {
  if (tab === 'leaderboard') fetchLeaderboard()
})
</script>

<template>
  <div class="app">
    <header>
      <h1>⛏ MCLog</h1>
      <p class="subtitle">Minecraft 聊天日志搜索</p>
    </header>

    <nav class="tabs">
      <button :class="{ active: activeTab === 'search' }" @click="activeTab = 'search'">🔍 搜索</button>
      <button :class="{ active: activeTab === 'leaderboard' }" @click="activeTab = 'leaderboard'">🏆 排行榜</button>
    </nav>

    <!-- Search -->
    <section v-show="activeTab === 'search'" class="panel">
      <div class="search-bar">
        <input
          v-model="searchQuery"
          placeholder="搜索玩家名或聊天内容…"
          @keydown="onSearchKeydown"
          autofocus
        />
        <button class="btn-primary" :disabled="searchLoading || !searchQuery.trim()" @click="doSearch(1)">
          {{ searchLoading ? '搜索中…' : '搜索' }}
        </button>
      </div>

      <div class="search-options">
        <label>
          排序
          <select v-model="searchSort" :disabled="searchLoading" @change="onSearchSortChange">
            <option value="relevance">相关度</option>
            <option value="time_desc">时间从新到旧</option>
            <option value="time_asc">时间从旧到新</option>
          </select>
        </label>
      </div>

      <div v-if="searchError" class="error">{{ searchError }}</div>

      <div v-if="hasSearched && !searchLoading" class="result-meta">
        共 <strong>{{ searchTotal }}</strong> 条结果，第 {{ searchPage }} / {{ totalPages }} 页
      </div>

      <ul v-if="searchResults.length" class="results">
        <li v-for="(hit, i) in searchResults" :key="i" class="hit">
          <img
            class="avatar"
            :src="`https://identicraft.js.org/avatar/${hit.player}/32.png`"
            :alt="hit.player"
            width="32"
            height="32"
          />
          <div class="hit-body">
            <span class="ts">{{ hit.timestamp }}</span>
            <span v-if="hit.server_name" class="server-name">{{ hit.server_name }}</span>
            <span class="player">&lt;{{ hit.player }}&gt;</span>
            <span class="msg">{{ hit.message }}</span>
          </div>
        </li>
      </ul>

      <div v-else-if="hasSearched && !searchLoading" class="empty">无结果</div>

      <!-- Pagination -->
      <div v-if="totalPages > 1" class="pagination">
        <button :disabled="searchPage <= 1" @click="doSearch(searchPage - 1)">‹</button>
        <template v-for="p in pageWindow" :key="p">
          <span v-if="p === '…'" class="ellipsis">…</span>
          <button
            v-else
            :class="{ active: p === searchPage }"
            @click="doSearch(p as number)"
          >{{ p }}</button>
        </template>
        <button :disabled="searchPage >= totalPages" @click="doSearch(searchPage + 1)">›</button>
      </div>
    </section>

    <!-- Leaderboard -->
    <section v-show="activeTab === 'leaderboard'" class="panel">
      <div class="leaderboard-controls">
        <label>显示前
          <select v-model="leaderboardLimit" @change="fetchLeaderboard">
            <option :value="20">20</option>
            <option :value="50">50</option>
            <option :value="100">100</option>
            <option :value="200">200</option>
          </select>
          名玩家
        </label>
        <button class="btn-primary" :disabled="leaderboardLoading" @click="fetchLeaderboard">
          {{ leaderboardLoading ? '加载中…' : '刷新' }}
        </button>
      </div>

      <div v-if="leaderboardError" class="error">{{ leaderboardError }}</div>

      <table v-if="leaderboard.length" class="lb-table">
        <thead>
          <tr><th>#</th><th>玩家</th><th>消息数</th><th>占比</th></tr>
        </thead>
        <tbody>
          <tr v-for="(entry, i) in leaderboard" :key="entry.player">
            <td class="rank">
              <span v-if="i === 0">🥇</span>
              <span v-else-if="i === 1">🥈</span>
              <span v-else-if="i === 2">🥉</span>
              <span v-else>{{ i + 1 }}</span>
            </td>
            <td class="lb-player">{{ entry.player }}</td>
            <td class="lb-count">{{ entry.count.toLocaleString() }}</td>
            <td class="lb-bar-cell">
              <div class="lb-bar">
                <div
                  class="lb-bar-fill"
                  :style="{ width: (entry.count / leaderboard[0].count * 100).toFixed(1) + '%' }"
                ></div>
              </div>
            </td>
          </tr>
        </tbody>
      </table>

      <div v-else-if="!leaderboardLoading" class="empty">暂无数据</div>
    </section>
  </div>
</template>

<style>
*, *::before, *::after { box-sizing: border-box; margin: 0; padding: 0; }

body {
  background: #0f0f13;
  color: #e0e0e0;
  font-family: 'Segoe UI', system-ui, sans-serif;
  min-height: 100vh;
}

.app {
  max-width: 860px;
  margin: 0 auto;
  padding: 2rem 1rem 4rem;
}

header {
  text-align: center;
  margin-bottom: 2rem;
}

header h1 {
  font-size: 2rem;
  font-weight: 700;
  letter-spacing: .05em;
  color: #a78bfa;
}

.subtitle {
  color: #666;
  margin-top: .25rem;
  font-size: .9rem;
}

/* Tabs */
.tabs {
  display: flex;
  gap: .5rem;
  margin-bottom: 1.5rem;
  border-bottom: 1px solid #222;
  padding-bottom: .75rem;
}

.tabs button {
  background: none;
  border: 1px solid #333;
  color: #999;
  padding: .45rem 1.1rem;
  border-radius: 6px;
  cursor: pointer;
  font-size: .9rem;
  transition: all .15s;
}

.tabs button:hover { border-color: #555; color: #ccc; }
.tabs button.active { border-color: #7c3aed; color: #a78bfa; background: #1e1330; }

/* Panel */
.panel { animation: fadeIn .15s ease; }
@keyframes fadeIn { from { opacity: 0; transform: translateY(4px); } to { opacity: 1; } }

/* Search bar */
.search-bar {
  display: flex;
  gap: .5rem;
  margin-bottom: 1rem;
}

.search-bar input {
  flex: 1;
  background: #1a1a22;
  border: 1px solid #333;
  border-radius: 8px;
  color: #e0e0e0;
  font-size: 1rem;
  padding: .6rem 1rem;
  outline: none;
  transition: border-color .15s;
}

.search-bar input:focus { border-color: #7c3aed; }

.search-options {
  display: flex;
  justify-content: flex-end;
  margin: -.35rem 0 .9rem;
}

.search-options label {
  color: #888;
  font-size: .85rem;
  display: flex;
  align-items: center;
  gap: .45rem;
}

.search-options select {
  background: #1a1a22;
  border: 1px solid #333;
  border-radius: 5px;
  color: #e0e0e0;
  padding: .3rem .5rem;
  font-size: .85rem;
}

.search-options select:disabled { opacity: .5; }

.btn-primary {
  background: #7c3aed;
  border: none;
  border-radius: 8px;
  color: #fff;
  cursor: pointer;
  font-size: .95rem;
  padding: .6rem 1.4rem;
  transition: background .15s;
  white-space: nowrap;
}

.btn-primary:hover:not(:disabled) { background: #6d28d9; }
.btn-primary:disabled { opacity: .5; cursor: default; }

.result-meta { color: #888; font-size: .85rem; margin-bottom: .75rem; }

.error { color: #f87171; background: #2a1010; border: 1px solid #7f1d1d; border-radius: 6px; padding: .6rem 1rem; margin-bottom: 1rem; font-size: .9rem; }

/* Results */
.results {
  list-style: none;
  display: flex;
  flex-direction: column;
  gap: .35rem;
}

.hit {
  background: #16161e;
  border: 1px solid #222;
  border-radius: 6px;
  padding: .55rem .9rem;
  font-size: .88rem;
  display: flex;
  gap: .75rem;
  align-items: flex-start;
}

.avatar {
  width: 32px;
  height: 32px;
  border-radius: 4px;
  flex-shrink: 0;
  image-rendering: pixelated;
  margin-top: .05rem;
}

.hit-body {
  display: flex;
  gap: .5rem;
  flex-wrap: wrap;
  align-items: baseline;
  font-family: 'Cascadia Code', 'Consolas', monospace;
  flex: 1;
  min-width: 0;
}

.ts { color: #555; white-space: nowrap; }
.server-name {
  color: #fbbf24;
  background: rgba(251, 191, 36, .1);
  border: 1px solid rgba(251, 191, 36, .28);
  border-radius: 4px;
  padding: .08rem .35rem;
  max-width: 12rem;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.player { color: #a78bfa; font-weight: 600; white-space: nowrap; }
.msg { color: #d1d5db; word-break: break-word; flex: 1; min-width: 0; }

.empty { text-align: center; color: #555; padding: 3rem 0; }

/* Pagination */
.pagination {
  display: flex;
  gap: .3rem;
  justify-content: center;
  flex-wrap: wrap;
  margin-top: 1.25rem;
}

.pagination button {
  background: #1a1a22;
  border: 1px solid #333;
  border-radius: 5px;
  color: #ccc;
  cursor: pointer;
  min-width: 2rem;
  padding: .3rem .5rem;
  font-size: .85rem;
  transition: all .12s;
}

.pagination button:hover:not(:disabled) { border-color: #7c3aed; color: #a78bfa; }
.pagination button.active { background: #7c3aed; border-color: #7c3aed; color: #fff; }
.pagination button:disabled { opacity: .35; cursor: default; }
.pagination .ellipsis { color: #555; padding: .3rem .25rem; }

/* Leaderboard */
.leaderboard-controls {
  display: flex;
  align-items: center;
  gap: 1rem;
  margin-bottom: 1.25rem;
}

.leaderboard-controls label {
  color: #999;
  font-size: .9rem;
  display: flex;
  align-items: center;
  gap: .4rem;
}

.leaderboard-controls select {
  background: #1a1a22;
  border: 1px solid #333;
  border-radius: 5px;
  color: #e0e0e0;
  padding: .25rem .5rem;
  font-size: .9rem;
}

.lb-table {
  width: 100%;
  border-collapse: collapse;
  font-size: .9rem;
}

.lb-table th {
  text-align: left;
  color: #666;
  font-weight: 500;
  padding: .4rem .75rem;
  border-bottom: 1px solid #222;
  font-size: .8rem;
  text-transform: uppercase;
  letter-spacing: .05em;
}

.lb-table td {
  padding: .5rem .75rem;
  border-bottom: 1px solid #18181f;
}

.lb-table tr:last-child td { border-bottom: none; }
.lb-table tr:hover td { background: #1a1a24; }

.rank { width: 2.5rem; text-align: center; color: #888; }
.lb-player { font-family: monospace; color: #a78bfa; font-weight: 600; }
.lb-count { width: 6rem; text-align: right; font-variant-numeric: tabular-nums; color: #e0e0e0; }

.lb-bar-cell { width: 40%; padding-right: 1rem; }
.lb-bar { background: #1e1e2a; border-radius: 3px; height: 8px; overflow: hidden; }
.lb-bar-fill { background: linear-gradient(90deg, #7c3aed, #a78bfa); height: 100%; border-radius: 3px; transition: width .3s; }
</style>
