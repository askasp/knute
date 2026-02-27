defmodule Knute.TUI.Keybindings do
  @moduledoc "Vim modal keybinding dispatch."
  alias Knute.TUI.Model

  # Key constants from ex_termbox
  @key_enter 13
  @key_tab 9
  @key_esc 27
  @key_backspace 127
  @key_backspace2 8

  # Normal mode dispatch
  def handle_normal(%{ch: ?j}, model), do: move_cursor(model, 1)
  def handle_normal(%{ch: ?k}, model), do: move_cursor(model, -1)

  def handle_normal(%{ch: ch}, model) when ch in [?J], do: scroll_preview(model, 3)
  def handle_normal(%{ch: ch}, model) when ch in [?K], do: scroll_preview(model, -3)

  def handle_normal(%{ch: ?g}, model), do: %{model | cursor: 0, scroll_offset: 0}
  def handle_normal(%{ch: ?G}, model) do
    max = max(length(Model.current_list(model)) - 1, 0)
    %{model | cursor: max}
  end

  def handle_normal(%{key: @key_enter}, model), do: handle_attach(model)
  def handle_normal(%{ch: ?o}, model), do: handle_attach(model)

  def handle_normal(%{ch: ?s}, model), do: handle_start_agent(model)

  def handle_normal(%{key: @key_tab}, model), do: cycle_preview_tab(model)

  def handle_normal(%{ch: ?1}, model), do: switch_view(model, :sessions)
  def handle_normal(%{ch: ?2}, model), do: switch_view(model, :issues)

  def handle_normal(%{ch: ?n}, model) do
    %{model | mode: :command, command_buffer: "new "}
  end

  def handle_normal(%{ch: ?d}, model), do: handle_kill(model)
  def handle_normal(%{ch: ?p}, model), do: handle_create_pr(model)

  def handle_normal(%{ch: ?w}, model), do: handle_toggle_watchers(model)
  def handle_normal(%{ch: ?r}, model), do: handle_refresh(model)

  def handle_normal(%{ch: ?:}, model) do
    %{model | mode: :command, command_buffer: ""}
  end

  def handle_normal(%{ch: ??}, model) do
    %{model | mode: :help}
  end

  def handle_normal(_event, model), do: model

  # Command mode dispatch
  def handle_command(%{key: @key_esc}, model) do
    %{model | mode: :normal, command_buffer: ""}
  end

  def handle_command(%{key: @key_enter}, model) do
    result = execute_command(model.command_buffer, model)
    %{result | mode: :normal, command_buffer: ""}
  end

  def handle_command(%{key: key}, model) when key in [@key_backspace, @key_backspace2] do
    buffer = model.command_buffer

    if String.length(buffer) > 0 do
      %{model | command_buffer: String.slice(buffer, 0..-2//1)}
    else
      %{model | mode: :normal, command_buffer: ""}
    end
  end

  def handle_command(%{ch: ch}, model) when ch > 0 do
    %{model | command_buffer: model.command_buffer <> <<ch::utf8>>}
  end

  def handle_command(_event, model), do: model

  # Help mode dispatch
  def handle_help(%{ch: ??}, model), do: %{model | mode: :normal}
  def handle_help(%{key: @key_esc}, model), do: %{model | mode: :normal}
  def handle_help(_event, model), do: model

  # Command execution
  defp execute_command("new " <> branch_name, model) do
    branch_name = String.trim(branch_name)

    if branch_name == "" do
      Model.set_flash(model, "Usage: :new <branch-name>", :error)
    else
      repo_root = model.repo_root || "."

      case Knute.Worktree.create(repo_root, 0, branch_name) do
        {:ok, _wt} ->
          Model.set_flash(model, "Created worktree: #{branch_name}")

        {:error, reason} ->
          Model.set_flash(model, "Error: #{reason}", :error)
      end
    end
  end

  defp execute_command("kill", model), do: handle_kill(model)
  defp execute_command("pr", model), do: handle_create_pr(model)

  defp execute_command("set max_parallel " <> n_str, model) do
    case Integer.parse(String.trim(n_str)) do
      {n, _} when n > 0 ->
        Application.put_env(:knute, :max_parallel, n)
        Model.set_flash(model, "max_parallel set to #{n}")

      _ ->
        Model.set_flash(model, "Invalid number", :error)
    end
  end

  defp execute_command(cmd, model) do
    Model.set_flash(model, "Unknown command: #{cmd}", :error)
  end

  # Action handlers
  defp move_cursor(model, delta) do
    %{model | cursor: model.cursor + delta} |> Model.clamp_cursor()
  end

  defp scroll_preview(model, delta) do
    %{model | preview_scroll: max(model.preview_scroll + delta, 0)}
  end

  defp cycle_preview_tab(model) do
    next =
      case model.preview_tab do
        :output -> :diff
        :diff -> :issue
        :issue -> :output
      end

    %{model | preview_tab: next, preview_scroll: 0}
  end

  defp switch_view(model, view) do
    %{model | view: view, cursor: 0, scroll_offset: 0, preview_scroll: 0}
  end

  defp handle_attach(model) do
    case Model.selected_item(model) do
      nil ->
        model

      session when model.view == :sessions ->
        tmux_name = session[:tmux_name] || session[:branch]

        if tmux_name do
          :persistent_term.put(:knute_exit_reason, {:attach, tmux_name})

          # Stop the TUI to release the terminal
          if tui_sup = :persistent_term.get(:knute_tui_sup, nil) do
            spawn(fn -> Supervisor.stop(tui_sup) end)
          end
        end

        model

      _ ->
        model
    end
  end

  defp handle_start_agent(model) do
    case Model.selected_item(model) do
      nil ->
        Model.set_flash(model, "No item selected", :error)

      item when model.view == :issues ->
        issue = %{
          number: item[:number],
          title: item[:title],
          body: item[:body],
          depends_on: item[:depends_on] || []
        }

        case Knute.AgentPool.request_slot(issue) do
          :granted ->
            spawn(fn -> Knute.Agent.start_for_issue(issue) end)
            Model.set_flash(model, "Starting agent for ##{issue.number}")

          {:queued, pos} ->
            Knute.AgentOutput.set_status(issue.number, :queued)
            Model.set_flash(model, "Queued ##{issue.number} at position #{pos}")
        end

      _ ->
        Model.set_flash(model, "Switch to issues view (2) to start agents", :error)
    end
  end

  defp handle_kill(model) do
    case Model.selected_item(model) do
      nil ->
        Model.set_flash(model, "No item selected", :error)

      session when model.view == :sessions ->
        issue_number = session[:issue_number]

        # Stop agent if running
        Knute.Agent.stop(issue_number)

        # Kill tmux session
        if tmux_name = session[:tmux_name] do
          Knute.Tmux.kill_session(tmux_name)
        end

        # Remove worktree
        repo_root = model.repo_root || "."

        if path = session[:path] do
          Knute.Worktree.remove(repo_root, path)
        end

        # Release lock
        Knute.Lock.release(issue_number)
        Knute.AgentOutput.clear(issue_number)

        Model.set_flash(model, "Killed session ##{issue_number}")

      _ ->
        Model.set_flash(model, "Switch to sessions view (1) to kill", :error)
    end
  end

  defp handle_create_pr(model) do
    case Model.selected_item(model) do
      nil ->
        Model.set_flash(model, "No item selected", :error)

      session when model.view == :sessions ->
        issue_number = session[:issue_number]

        spawn(fn ->
          case Knute.GitHub.PullRequests.create_for_issue(issue_number) do
            {:ok, _url} -> :ok
            {:error, _} -> :ok
          end
        end)

        Model.set_flash(model, "Creating PR for ##{issue_number}...")

      _ ->
        Model.set_flash(model, "Switch to sessions view (1) to create PR", :error)
    end
  end

  defp handle_toggle_watchers(model) do
    case Knute.Watcher.Supervisor.toggle() do
      :enabled ->
        %{model | watchers_enabled: true} |> Model.set_flash("Watchers enabled")

      :disabled ->
        %{model | watchers_enabled: false} |> Model.set_flash("Watchers disabled")
    end
  end

  defp handle_refresh(model) do
    spawn(fn ->
      if Process.whereis(Knute.GitHub.Issues), do: Knute.GitHub.Issues.refresh()
    end)

    Model.set_flash(model, "Refreshing...")
  end
end
