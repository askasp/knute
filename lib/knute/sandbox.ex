defmodule Knute.Sandbox do
  @moduledoc """
  Builds bwrap (bubblewrap) command as pure data.
  Returns {executable, args_list} tuple consumed by Erlang Ports.
  Falls back to unsandboxed execution if bwrap is not available.
  """

  @ro_bind_paths ~w[/usr /lib /lib64 /bin /sbin /etc]
  @home_ro_paths ~w[.ssh .gnupg .config/gh .gitconfig .local .nvm .npm .config/npm]
  @rw_paths ~w[/tmp]

  def build_command(worktree_path, repo_root, command, args) when is_list(args) do
    case System.find_executable("bwrap") do
      nil ->
        # No bwrap available, run unsandboxed
        {command, args}

      bwrap_path ->
        home = System.get_env("HOME")

        bwrap_args =
          []
          |> add_ro_binds(@ro_bind_paths)
          |> add_home_ro_binds(home, @home_ro_paths)
          |> add_ro_bind(Path.join(repo_root, ".git"))
          |> add_rw_binds(@rw_paths)
          |> add_rw_bind(worktree_path)
          |> add_rw_bind(Path.join(home, ".claude"))
          |> add_proc()
          |> add_dev()
          |> add_namespaces()
          |> add_env(home)
          |> List.flatten()
          |> Kernel.++([command | args])

        {bwrap_path, bwrap_args}
    end
  end

  defp add_ro_binds(args, paths) do
    Enum.reduce(paths, args, fn path, acc ->
      if File.exists?(path), do: add_ro_bind(acc, path), else: acc
    end)
  end

  defp add_home_ro_binds(args, home, rel_paths) do
    Enum.reduce(rel_paths, args, fn rel, acc ->
      path = Path.join(home, rel)
      if File.exists?(path), do: acc ++ ["--ro-bind", path, path], else: acc
    end)
  end

  defp add_ro_bind(args, path) do
    if File.exists?(path), do: args ++ ["--ro-bind", path, path], else: args
  end

  defp add_rw_binds(args, paths) do
    Enum.reduce(paths, args, fn path, acc ->
      add_rw_bind(acc, path)
    end)
  end

  defp add_rw_bind(args, path) do
    if File.exists?(path), do: args ++ ["--bind", path, path], else: args
  end

  defp add_proc(args), do: args ++ ["--proc", "/proc"]
  defp add_dev(args), do: args ++ ["--dev", "/dev"]

  defp add_namespaces(args) do
    args ++ ["--unshare-pid", "--unshare-ipc"]
  end

  defp add_env(args, home) do
    args ++ ["--setenv", "HOME", home, "--setenv", "PATH", System.get_env("PATH", "/usr/bin:/bin")]
  end
end
