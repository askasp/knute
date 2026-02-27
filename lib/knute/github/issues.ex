defmodule Knute.GitHub.Issues do
  @moduledoc "Fetch/cache GitHub issues, parse dependencies."
  use GenServer

  @dependency_patterns [
    ~r/depends\s+on\s+#(\d+)/i,
    ~r/after\s+#(\d+)/i,
    ~r/blocked\s+by\s+#(\d+)/i
  ]

  def start_link(opts \\ []) do
    GenServer.start_link(__MODULE__, opts, name: __MODULE__)
  end

  def list(opts \\ []) do
    GenServer.call(__MODULE__, {:list, opts}, 15_000)
  end

  def get(issue_number) do
    GenServer.call(__MODULE__, {:get, issue_number}, 15_000)
  end

  def refresh do
    GenServer.cast(__MODULE__, :refresh)
  end

  def labeled_issues do
    GenServer.call(__MODULE__, :labeled_issues, 15_000)
  end

  # Direct fetch without GenServer (for use before GenServer is started)

  def fetch_issues(label \\ nil) do
    args =
      ["issue", "list", "--json", "number,title,body,labels,state,assignees", "--state", "open", "--limit", "100"]

    args = if label, do: args ++ ["--label", label], else: args

    case System.cmd("gh", args, stderr_to_stdout: true) do
      {output, 0} ->
        issues =
          output
          |> Jason.decode!(keys: :atoms)
          |> Enum.map(&parse_issue/1)

        {:ok, issues}

      {err, _} ->
        {:error, String.trim(err)}
    end
  end

  def fetch_issue(issue_number) do
    case System.cmd(
           "gh",
           ["issue", "view", to_string(issue_number), "--json", "number,title,body,labels,state,assignees"],
           stderr_to_stdout: true
         ) do
      {output, 0} ->
        issue = output |> Jason.decode!(keys: :atoms) |> parse_issue()
        {:ok, issue}

      {err, _} ->
        {:error, String.trim(err)}
    end
  end

  def parse_dependencies(body) when is_binary(body) do
    @dependency_patterns
    |> Enum.flat_map(fn pattern ->
      Regex.scan(pattern, body)
      |> Enum.map(fn [_, num] -> String.to_integer(num) end)
    end)
    |> Enum.uniq()
  end

  def parse_dependencies(_), do: []

  # GenServer callbacks

  @impl true
  def init(_opts) do
    {:ok, %{issues: [], last_fetch: nil}, {:continue, :initial_fetch}}
  end

  @impl true
  def handle_continue(:initial_fetch, state) do
    state = do_refresh(state)
    {:noreply, state}
  end

  @impl true
  def handle_call({:list, _opts}, _from, state) do
    {:reply, state.issues, state}
  end

  def handle_call({:get, issue_number}, _from, state) do
    issue = Enum.find(state.issues, fn i -> i.number == issue_number end)
    {:reply, issue, state}
  end

  def handle_call(:labeled_issues, _from, state) do
    label = Knute.Config.agent_label()

    labeled =
      Enum.filter(state.issues, fn issue ->
        Enum.any?(issue.labels, fn l -> l == label end)
      end)

    {:reply, labeled, state}
  end

  @impl true
  def handle_cast(:refresh, state) do
    {:noreply, do_refresh(state)}
  end

  defp do_refresh(state) do
    case fetch_issues() do
      {:ok, issues} ->
        %{state | issues: issues, last_fetch: DateTime.utc_now()}

      {:error, _} ->
        state
    end
  end

  defp parse_issue(raw) do
    labels = Enum.map(raw[:labels] || [], fn l -> l[:name] || l end)

    %{
      number: raw[:number],
      title: raw[:title] || "",
      body: raw[:body] || "",
      labels: labels,
      state: raw[:state] || "open",
      depends_on: parse_dependencies(raw[:body]),
      assignees: Enum.map(raw[:assignees] || [], fn a -> a[:login] || a end)
    }
  end
end
