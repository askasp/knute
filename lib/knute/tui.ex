defmodule Knute.TUI do
  @moduledoc "Ratatouille TUI application."
  @behaviour Ratatouille.App

  import Ratatouille.View
  alias Knute.TUI.{Model, Keybindings}
  alias Knute.TUI.Views.{SessionList, IssueList, Preview, CommandBar, HelpOverlay}

  @impl true
  def init(%{window: window}) do
    repo_root =
      case Application.get_env(:knute, :repo_path) do
        nil ->
          case Knute.Git.repo_root() do
            {:ok, root} -> root
            _ -> nil
          end

        path ->
          path
      end

    repo_name =
      case repo_root do
        nil -> nil
        root ->
          case Knute.Git.repo_name(root) do
            {:ok, name} -> name
            _ -> Path.basename(root)
          end
      end

    sessions = load_sessions(repo_root)
    issues = load_issues()

    %Model{
      repo_root: repo_root,
      repo_name: repo_name,
      window: window,
      sessions: sessions,
      issues: issues
    }
  end

  @impl true
  def update(model, msg) do
    case msg do
      {:event, %{ch: _} = event} ->
        dispatch_event(model, event)

      {:event, %{key: _} = event} ->
        dispatch_event(model, event)

      {:resize, event} ->
        %{model | window: %{width: event.w, height: event.h}}

      :tick ->
        model
        |> refresh_sessions()
        |> Model.tick_flash()
        |> Map.update!(:tick, &(&1 + 1))

      _ ->
        model
    end
  end

  @impl true
  def subscribe(_model) do
    Ratatouille.Runtime.Subscription.interval(500, :tick)
  end

  @impl true
  def render(model) do
    main_content =
      row do
        column(size: 4) do
          SessionList.render(model)

          if model.view == :issues do
            IssueList.render(model)
          end
        end

        column(size: 8) do
          Preview.render(model)
        end
      end

    bottom = CommandBar.render(model)

    base =
      view(bottom_bar: bottom) do
        main_content
      end

    if model.mode == :help do
      view(bottom_bar: bottom) do
        main_content
        HelpOverlay.render(model)
      end
    else
      base
    end
  end

  # Private

  defp dispatch_event(model, event) do
    case model.mode do
      :normal -> Keybindings.handle_normal(event, model)
      :command -> Keybindings.handle_command(event, model)
      :help -> Keybindings.handle_help(event, model)
    end
  end

  defp refresh_sessions(model) do
    sessions = load_sessions(model.repo_root)
    issues = if rem(model.tick, 60) == 0, do: load_issues(), else: model.issues

    %{model | sessions: sessions, issues: issues}
    |> Model.clamp_cursor()
  end

  defp load_sessions(nil), do: []

  defp load_sessions(repo_root) do
    case Knute.Worktree.list(repo_root) do
      {:ok, worktrees} ->
        Enum.map(worktrees, fn wt ->
          issue_number = wt[:issue_number]
          status = if issue_number, do: Knute.AgentOutput.get_status(issue_number), else: nil

          slug =
            case wt[:branch] do
              "issue-" <> rest -> rest |> String.split("-", parts: 2) |> List.last()
              branch -> branch
            end

          tmux_name =
            if issue_number do
              Knute.Tmux.session_name(issue_number, slug || "")
            else
              nil
            end

          Map.merge(wt, %{
            status: status,
            slug: slug,
            tmux_name: tmux_name
          })
        end)

      _ ->
        []
    end
  end

  defp load_issues do
    case Knute.GitHub.Issues.fetch_issues() do
      {:ok, issues} -> issues
      _ -> []
    end
  end
end
