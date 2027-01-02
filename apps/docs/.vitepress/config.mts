import { defineConfig } from 'vitepress'

export default defineConfig({
  title: 'Fluffmind',
  description:
    'Notes as plain Markdown files with wikilinks, on your computer or your own server, with MCP and a CLI for AI agents.',
  base: '/fluffmind/docs/',
  cleanUrls: true,
  lastUpdated: true,
  themeConfig: {
    nav: [
      { text: 'Guide', link: '/guide/getting-started' },
      { text: 'Self-hosting', link: '/guide/self-hosting' },
      { text: 'Developers & agents', link: '/guide/agents' },
      { text: 'Contribute', link: '/contribute/overview' },
    ],
    sidebar: [
      {
        text: 'Start here',
        items: [
          { text: 'Install', link: '/guide/install' },
          { text: 'Android', link: '/guide/android' },
          { text: 'Getting started', link: '/guide/getting-started' },
          { text: 'Coming from Obsidian or Notion', link: '/guide/coming-from' },
        ],
      },
      {
        text: 'Write and organise',
        items: [
          { text: 'Writing notes', link: '/guide/writing' },
          { text: 'Links, tags and graph', link: '/guide/links-tags-graph' },
          { text: 'Search and navigate', link: '/guide/finding' },
          { text: 'Organise notes and folders', link: '/guide/organise-notes' },
          { text: 'Images and PDFs', link: '/guide/attachments' },
          { text: 'Templates', link: '/guide/templates' },
          { text: 'Kanban boards', link: '/guide/boards' },
          { text: 'Note history', link: '/guide/history' },
          { text: 'Keyboard shortcuts', link: '/guide/shortcuts' },
        ],
      },
      {
        text: 'Sync and share',
        items: [
          { text: 'Sync with WebDAV or S3', link: '/guide/sync' },
          { text: 'Syncthing and rclone', link: '/guide/sync-interop' },
          { text: 'Public links to HTML pages', link: '/guide/public-links' },
          { text: 'Connect to a remote server', link: '/guide/remote-servers' },
        ],
      },
      {
        text: 'Run your own server',
        items: [
          { text: 'Self-hosting', link: '/guide/self-hosting' },
          { text: 'Locks, accounts and security', link: '/guide/accounts-and-security' },
        ],
      },
      {
        text: 'Developers and AI agents',
        items: [
          { text: 'Agent access: MCP, CLI & skill', link: '/guide/agents' },
          { text: 'MCP for AI agents', link: '/guide/mcp' },
          { text: 'Commands and settings', link: '/guide/reference' },
        ],
      },
      {
        text: 'Help',
        items: [
          { text: 'Troubleshooting and FAQ', link: '/guide/troubleshooting' },
          { text: 'Android privacy policy', link: '/privacy' },
          { text: 'Confidentialité (Android)', link: '/fr/privacy' },
        ],
      },
      {
        text: 'Contribute',
        collapsed: true,
        items: [
          { text: 'Overview', link: '/contribute/overview' },
          { text: 'Dev setup', link: '/contribute/dev-setup' },
          { text: 'Architecture', link: '/contribute/architecture' },
          { text: 'Agent conventions', link: '/contribute/agent-conventions' },
        ],
      },
    ],
    socialLinks: [
      {
        icon: 'github',
        link: 'https://github.com/chatondearu/fluffmind',
      },
    ],
    editLink: {
      pattern:
        'https://github.com/chatondearu/fluffmind/edit/main/apps/docs/:path',
      text: 'Edit this page on GitHub',
    },
    outline: [2, 3],
    search: {
      provider: 'local',
    },
  },
})
