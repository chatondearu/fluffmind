--
-- PostgreSQL database dump (fixture for tests/migrate.rs: a v1 install, data only)
--

SET statement_timeout = 0;
SET client_encoding = 'UTF8';
SET standard_conforming_strings = on;
SELECT pg_catalog.set_config('search_path', '', false);

--
-- Data for Name: user; Type: TABLE DATA; Schema: public; Owner: fluffmind
--

COPY public."user" (id, name, email, email_verified, image, created_at, updated_at, role, disabled_at) FROM stdin;
u_alice	Alice Martin	alice@example.org	t	\N	2026-01-02 10:00:00	2026-01-02 10:00:00	admin	\N
u_bob	Bob	bob@example.org	f	\N	2026-01-03 10:00:00	2026-01-03 10:00:00	owner	\N
u_carol	Carol\tQ	carol@example.org	f	\N	2026-01-04 10:00:00	2026-01-04 10:00:00	owner	\N
u_dave	Dave	dave@example.org	f	\N	2026-01-05 10:00:00	2026-01-05 10:00:00	owner	2026-02-01 09:00:00
\.


--
-- Data for Name: account; Type: TABLE DATA; Schema: public; Owner: fluffmind
--

COPY public.account (id, account_id, provider_id, user_id, access_token, refresh_token, id_token, access_token_expires_at, refresh_token_expires_at, scope, password, created_at, updated_at) FROM stdin;
a1	u_alice	credential	u_alice	\N	\N	\N	\N	\N	\N	9f1c:ab12	2026-01-02 10:00:00	2026-01-02 10:00:00
\.


--
-- Data for Name: organization; Type: TABLE DATA; Schema: public; Owner: fluffmind
--

COPY public.organization (id, name, slug, logo, created_at, metadata) FROM stdin;
o_acme	Acme	acme	\N	2026-01-02 10:00:00	\N
o_beta	Beta	beta	\N	2026-01-02 10:00:00	\N
o_gamma	Gamma	gamma	\N	2026-01-02 10:00:00	\N
\.


--
-- Data for Name: member; Type: TABLE DATA; Schema: public; Owner: fluffmind
--

COPY public.member (id, organization_id, user_id, role, created_at) FROM stdin;
m1	o_acme	u_alice	owner	2026-01-02 10:00:00
m2	o_acme	u_bob	write	2026-01-03 10:00:00
m3	o_acme	u_carol	member	2026-01-04 10:00:00
m4	o_beta	u_bob	read	2026-01-03 10:00:00
m5	o_gamma	u_alice	owner	2026-01-02 10:00:00
m6	o_beta	u_dave	write	2026-01-05 10:00:00
\.


--
-- Data for Name: workspace_config; Type: TABLE DATA; Schema: public; Owner: fluffmind
--

COPY public.workspace_config (organization_id, vault_path, git_remote_url, git_branch, created_at, agent_enabled, content_roots, sync_mode) FROM stdin;
o_acme	/data/workspaces/o_acme	https://x-access-token:s3cret@github.com/o/acme.git	main	2026-01-02 10:00:00	t	{}	git-live
o_beta	/data/workspaces/o_beta	\N	main	2026-01-02 10:00:00	f	{foam,"my notes"}	mesh-live
o_gamma	/data/workspaces/o_gamma	\N	main	2026-01-02 10:00:00	f	{}	git-live
\.


--
-- Data for Name: workspace_github_link; Type: TABLE DATA; Schema: public; Owner: fluffmind
--

COPY public.workspace_github_link (organization_id, owner, repo, auth_mode, installation_id, sync_token, last_synced_at) FROM stdin;
o_acme	o	acme	app	123	\N	\N
\.


--
-- Data for Name: workspace_agent_token; Type: TABLE DATA; Schema: public; Owner: fluffmind
--

COPY public.workspace_agent_token (id, organization_id, name, scope, token_prefix, token_hash, created_by_user_id, created_at, last_used_at, revoked_at) FROM stdin;
t1	o_acme	cli	write	abcd	h1	u_alice	2026-01-06 10:00:00	\N	\N
t2	o_acme	ci	read	efgh	h2	u_alice	2026-01-06 10:00:00	\N	\N
t3	o_beta	old	read	ijkl	h3	u_bob	2026-01-06 10:00:00	\N	2026-01-07 10:00:00
\.


--
-- PostgreSQL database dump complete
--

