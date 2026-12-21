import { defineConfig } from 'vitepress'

const base = process.env.DOCS_BASE ?? '/Mokka-Barista/'

export default defineConfig({
  title: 'Mokka Barista',
  description: 'Modular, self-hosted file server and personal cloud written in Rust.',
  lang: 'en-US',
  base,
  ignoreDeadLinks: false,
  head: [
    ['link', { rel: 'icon', type: 'image/svg+xml', href: `${base}favicon.svg` }],
  ],
  themeConfig: {
    logo: '/logo.svg',
    search: {
      provider: 'local',
    },
    nav: [
      { text: 'User Guide', link: '/user/' },
      { text: 'Operator Guide', link: '/operator/' },
      { text: 'GitHub', link: 'https://github.com/thaberkern/Mokka-Barista' },
    ],
    sidebar: {
      '/user/': [
        {
          text: 'User Guide',
          items: [
            { text: 'Overview & Sign-in', link: '/user/' },
            { text: 'Files & Spaces', link: '/user/files-and-spaces' },
            { text: 'Photo Stream', link: '/user/photo-stream' },
            { text: 'Uploads & Downloads', link: '/user/uploads-and-downloads' },
            { text: 'Preview & Editors', link: '/user/preview-and-editors' },
            { text: 'Tasks App', link: '/user/tasks' },
            { text: 'Notes App', link: '/user/notes' },
            { text: 'Sharing & Permissions', link: '/user/sharing' },
            { text: 'Full-Text Search', link: '/user/search' },
            { text: 'Clients & Desktop Sync', link: '/user/clients-and-sync' },
            { text: 'MCP & AI Agents', link: '/user/mcp-ai-agents' },
          ],
        },
      ],
      '/operator/': [
        {
          text: 'Operator Guide',
          items: [
            { text: 'Architecture Overview', link: '/operator/' },
            { text: 'Installation', link: '/operator/installation' },
            { text: 'Configuration Reference', link: '/operator/configuration' },
            { text: 'Reverse Proxy & HTTPS', link: '/operator/reverse-proxy' },
            { text: 'Administration', link: '/operator/administration' },
            { text: 'Backup, Restore & Updates', link: '/operator/backup-and-updates' },
            { text: 'Security & Hardening', link: '/operator/security' },
            { text: 'Troubleshooting', link: '/operator/troubleshooting' },
          ],
        },
      ],
    },
    editLink: {
      pattern: 'https://github.com/thaberkern/Mokka-Barista/edit/master/docs/:path',
      text: 'Edit this page on GitHub',
    },
    socialLinks: [
      { icon: 'github', link: 'https://github.com/thaberkern/Mokka-Barista' },
    ],
    footer: {
      message: 'Released under the Apache-2.0 License.',
      copyright: 'Mokka Barista',
    },
  },
})
